//! Localhost-only HTTP range bridge that serves torrent bytes as they arrive.
//!
//! Routes:
//! - `GET` / `HEAD /stream/{id}/{token}` -> 200 full, 206 partial, 404 bad
//!   id/token, 416 unsatisfiable/invalid Range.
//! - other methods -> 405 (handled by axum's method router).
//!
//! The capability token is checked in constant time and is scoped per torrent.
//! Bodies are produced by `ReaderStream` over a `FileStream` with a bounded
//! 64 KiB chunk buffer; when the client disconnects the body stream is dropped,
//! which drops the `FileStream` and releases its piece-priority registration.

use std::collections::HashMap;
use std::io::SeekFrom;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use laflix_core::models::TorrentFileInfo;
#[cfg(test)]
use bytes::Bytes;
use librqbit::ManagedTorrent;
use parking_lot::RwLock;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::media::content_type_for_name;
use crate::range::{select_range, RangeError};

/// Maximum number of bytes pulled from the torrent file stream per read.
const STREAM_CHUNK_SIZE: usize = 64 * 1024;

/// Registry of active/completed stream entries keyed by normalized info hash.
pub(crate) type Registry = Arc<RwLock<HashMap<String, Arc<StreamEntry>>>>;

/// Source of bytes for a stream entry. Production entries always hold a
/// `librqbit` managed torrent handle; tests can plug in an in-memory buffer to
/// exercise the HTTP layer without a network session.
pub(crate) enum StreamBackend {
    Torrent(Arc<ManagedTorrent>),
    #[cfg(test)]
    Memory(Arc<Vec<u8>>),
}

/// One registered bridge stream.
pub(crate) struct StreamEntry {
    pub id: String,
    pub info_hash: String,
    pub token: String,
    pub file_index: usize,
    pub file_name: String,
    pub file_len: u64,
    pub backend: StreamBackend,
    pub name: Option<String>,
    pub files: Vec<TorrentFileInfo>,
    pub selected_file: TorrentFileInfo,
    pub stream_url: String,
    /// Last observed bytes for the selected file, retained when librqbit's
    /// Error state no longer reports per-file progress.
    pub last_downloaded_bytes: std::sync::atomic::AtomicU64,
}

impl StreamEntry {
    pub(crate) fn torrent_handle(&self) -> Option<&Arc<ManagedTorrent>> {
        match &self.backend {
            StreamBackend::Torrent(handle) => Some(handle),
            #[cfg(test)]
            StreamBackend::Memory(_) => None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct BridgeState {
    pub registry: Registry,
}

/// Build the axum router for the range bridge.
pub(crate) fn router(registry: Registry) -> Router {
    Router::new()
        .route("/stream/{id}/{token}", get(handle_stream))
        .with_state(BridgeState { registry })
}

/// Constant-time comparison of two byte strings (length and contents).
///
/// The loop runs over the longer input and folds length differences into the
/// accumulator instead of returning early. Tokens are fixed-length 32-hex in
/// production; this implementation also behaves for arbitrary inputs.
pub(crate) fn constant_time_eq(expected: &[u8], provided: &[u8]) -> bool {
    let max_len = expected.len().max(provided.len());
    let mut diff: usize = expected.len() ^ provided.len();
    for i in 0..max_len {
        let a = expected.get(i).copied().unwrap_or(0);
        let b = provided.get(i).copied().unwrap_or(0);
        diff |= (a ^ b) as usize;
    }
    diff == 0
}

async fn handle_stream(
    State(state): State<BridgeState>,
    Path((id, token)): Path<(String, String)>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    // Clone the Arc under the lock, then release before any await.
    let entry = {
        let registry = state.registry.read();
        registry.get(&id).cloned()
    };
    let Some(entry) = entry else {
        return not_found();
    };

    if !constant_time_eq(entry.token.as_bytes(), token.as_bytes()) {
        return not_found();
    }

    let is_head = method == Method::HEAD;
    let total_len = entry.file_len;

    match select_range(&headers, total_len) {
        Err(RangeError::Malformed | RangeError::Unsatisfiable) => {
            return range_not_satisfiable(total_len);
        }
        Ok(None) => {
            // Full representation (possibly zero-length).
            let body_len = total_len;
            let start = 0;
            stream_response(&entry, start, body_len, false, is_head).await
        }
        Ok(Some((start, end))) => {
            // parse_range_header guarantees total_len > 0 and start <= end.
            let body_len = end.saturating_sub(start).saturating_add(1);
            stream_response(&entry, start, body_len, true, is_head).await
        }
    }
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "not found").into_response()
}

fn range_not_satisfiable(total_len: u64) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_RANGE,
        header_value_or_zero(&format!("bytes */{total_len}")),
    );
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    (StatusCode::RANGE_NOT_SATISFIABLE, headers).into_response()
}

fn header_value_or_zero(value: &str) -> HeaderValue {
    HeaderValue::from_str(value).unwrap_or_else(|_| HeaderValue::from_static("0"))
}

async fn stream_response(
    entry: &StreamEntry,
    start: u64,
    body_len: u64,
    partial: bool,
    is_head: bool,
) -> Response {
    let mut response_headers = HeaderMap::new();
    response_headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    response_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(content_type_for_name(&entry.file_name)),
    );
    response_headers.insert(
        header::CONTENT_LENGTH,
        header_value_or_zero(&body_len.to_string()),
    );

    let status = if partial {
        // `body_len >= 1` for every partial range produced by the parser.
        let end = start.saturating_add(body_len.saturating_sub(1));
        response_headers.insert(
            header::CONTENT_RANGE,
            header_value_or_zero(&format!("bytes {start}-{end}/{}", entry.file_len)),
        );
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    };

    let body = if is_head || body_len == 0 {
        Body::empty()
    } else {
        match open_body(entry, start, body_len).await {
            Ok(body) => body,
            Err(error) => {
                tracing::warn!(
                    id = %entry.id,
                    file_index = entry.file_index,
                    error = %error,
                    "torrent bridge failed to open file stream"
                );
                return (StatusCode::SERVICE_UNAVAILABLE, "stream unavailable").into_response();
            }
        }
    };

    let mut response = Response::new(body);
    *response.status_mut() = status;
    *response.headers_mut() = response_headers;
    response
}

async fn open_body(entry: &StreamEntry, start: u64, len: u64) -> Result<Body, String> {
    match &entry.backend {
        StreamBackend::Torrent(handle) => {
            // Waits until the initial file check finishes, then streams pieces
            // sequentially as they arrive (Pending while a piece is missing).
            let mut stream = Arc::clone(handle)
                .stream(entry.file_index)
                .await
                .map_err(|e| format!("{e:#}"))?;
            if start > 0 {
                stream
                    .seek(SeekFrom::Start(start))
                    .await
                    .map_err(|e| format!("{e:#}"))?;
            }
            let limited = stream.take(len);
            Ok(Body::from_stream(ReaderStream::with_capacity(
                limited,
                STREAM_CHUNK_SIZE,
            )))
        }
        #[cfg(test)]
        StreamBackend::Memory(bytes) => {
            let start_idx =
                usize::try_from(start).map_err(|_| "range offset overflow".to_string())?;
            let len_idx =
                usize::try_from(len).map_err(|_| "range length overflow".to_string())?;
            let end_idx = start_idx
                .checked_add(len_idx)
                .ok_or_else(|| "range end overflow".to_string())?;
            let slice = bytes
                .get(start_idx..end_idx)
                .ok_or_else(|| "range outside in-memory buffer".to_string())?;
            Ok(Body::from(Bytes::copy_from_slice(slice)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use axum::http::Request;
    use tower::ServiceExt;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";
    const ID: &str = "cfe1119f124881ca70f7306f32e292194c88c195";

    fn memory_entry(
        id: &str,
        token: &str,
        file_name: &str,
        content: &[u8],
    ) -> Arc<StreamEntry> {
        let len = content.len() as u64;
        let file = TorrentFileInfo {
            index: 0,
            name: file_name.to_string(),
            length: len,
            is_media: true,
            selected: true,
        };
        Arc::new(StreamEntry {
            id: id.to_string(),
            info_hash: id.to_string(),
            token: token.to_string(),
            file_index: 0,
            file_name: file_name.to_string(),
            file_len: len,
            backend: StreamBackend::Memory(Arc::new(content.to_vec())),
            name: Some("Test Movie".to_string()),
            files: vec![file.clone()],
            selected_file: file,
            stream_url: format!("http://127.0.0.1:0/stream/{id}/{token}"),
            last_downloaded_bytes: std::sync::atomic::AtomicU64::new(0),
        })
    }

    fn app_with(entry: Arc<StreamEntry>) -> Router {
        let registry: Registry = Arc::new(RwLock::new(HashMap::new()));
        registry.write().insert(entry.id.clone(), entry);
        router(registry)
    }

    async fn call(
        app: &Router,
        method: &str,
        uri: &str,
        range: Option<&str>,
    ) -> Response {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(range) = range {
            builder = builder.header(header::RANGE, range);
        }
        let request = builder.body(Body::empty()).expect("request builds");
        app.clone().oneshot(request).await.expect("router responds")
    }

    async fn body_bytes(response: Response) -> Bytes {
        to_bytes(response.into_body(), 1024 * 1024)
            .await
            .expect("body reads")
    }

    #[test]
    fn constant_time_eq_matches_and_rejects() {
        assert!(constant_time_eq(b"", b""));
        assert!(constant_time_eq(b"abcdef", b"abcdef"));
        assert!(!constant_time_eq(b"abcdef", b"abcdeg"));
        assert!(!constant_time_eq(b"abcdef", b"abcde"));
        assert!(!constant_time_eq(b"abcde", b"abcdef"));
        assert!(!constant_time_eq(b"", b"\0"));
        // Regression: a length difference that vanishes when truncated to u8.
        let zeros = vec![0u8; 256];
        assert!(!constant_time_eq(b"", &zeros));
    }

    #[tokio::test]
    async fn wrong_token_and_unknown_id_return_404() {
        let entry = memory_entry(ID, TOKEN, "movie.mkv", b"0123456789");
        let app = app_with(entry);

        for uri in [
            format!("/stream/{ID}/ffffffffffffffffffffffffffffffff"),
            format!("/stream/{ID}/{}", &TOKEN[..31]),
            format!("/stream/{ID}/{TOKEN}extra"),
            "/stream/0000000000000000000000000000000000000000/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                .to_string(),
        ] {
            let response = call(&app, "GET", &uri, None).await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "uri {uri}");
        }

        let ok = call(&app, "GET", &format!("/stream/{ID}/{TOKEN}"), None).await;
        assert_eq!(ok.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn full_and_partial_get() {
        let entry = memory_entry(ID, TOKEN, "movie.mkv", b"0123456789");
        let app = app_with(entry);
        let uri = format!("/stream/{ID}/{TOKEN}");

        let response = call(&app, "GET", &uri, None).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::ACCEPT_RANGES], "bytes");
        assert_eq!(response.headers()[header::CONTENT_TYPE], "video/x-matroska");
        assert_eq!(response.headers()[header::CONTENT_LENGTH], "10");
        assert!(response.headers().get(header::CONTENT_RANGE).is_none());
        assert_eq!(body_bytes(response).await, Bytes::from_static(b"0123456789"));

        let response = call(&app, "GET", &uri, Some("bytes=2-5")).await;
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes 2-5/10");
        assert_eq!(response.headers()[header::CONTENT_LENGTH], "4");
        assert_eq!(response.headers()[header::ACCEPT_RANGES], "bytes");
        assert_eq!(body_bytes(response).await, Bytes::from_static(b"2345"));

        let response = call(&app, "GET", &uri, Some("bytes=-3")).await;
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes 7-9/10");
        assert_eq!(body_bytes(response).await, Bytes::from_static(b"789"));

        let response = call(&app, "GET", &uri, Some("bytes=4-")).await;
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes 4-9/10");
        assert_eq!(body_bytes(response).await, Bytes::from_static(b"456789"));

        let response = call(&app, "GET", &uri, Some("bytes=8-999")).await;
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes 8-9/10");
        assert_eq!(body_bytes(response).await, Bytes::from_static(b"89"));
    }

    #[tokio::test]
    async fn head_returns_headers_without_body() {
        let entry = memory_entry(ID, TOKEN, "movie.mp4", b"0123456789");
        let app = app_with(entry);
        let uri = format!("/stream/{ID}/{TOKEN}");

        let response = call(&app, "HEAD", &uri, None).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "video/mp4");
        assert_eq!(response.headers()[header::CONTENT_LENGTH], "10");
        assert_eq!(body_bytes(response).await.len(), 0);

        let response = call(&app, "HEAD", &uri, Some("bytes=2-5")).await;
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes 2-5/10");
        assert_eq!(response.headers()[header::CONTENT_LENGTH], "4");
        assert_eq!(body_bytes(response).await.len(), 0);
    }

    #[tokio::test]
    async fn invalid_or_unsatisfiable_range_returns_416() {
        let entry = memory_entry(ID, TOKEN, "movie.webm", b"0123456789");
        let app = app_with(entry);
        let uri = format!("/stream/{ID}/{TOKEN}");

        for range in [
            "bytes=10-",
            "bytes=10-12",
            "bytes=5-2",
            "bytes=0-1,3-4",
            "bytes=abc",
            "items=0-1",
            "bytes=-0",
        ] {
            let response = call(&app, "GET", &uri, Some(range)).await;
            assert_eq!(
                response.status(),
                StatusCode::RANGE_NOT_SATISFIABLE,
                "range {range}"
            );
            assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes */10");
            assert_eq!(body_bytes(response).await.len(), 0);
        }
    }

    #[tokio::test]
    async fn empty_file_full_response_and_range() {
        let entry = memory_entry(ID, TOKEN, "empty.mp4", b"");
        let app = app_with(entry);
        let uri = format!("/stream/{ID}/{TOKEN}");

        let response = call(&app, "GET", &uri, None).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_LENGTH], "0");
        assert_eq!(body_bytes(response).await.len(), 0);

        let response = call(&app, "GET", &uri, Some("bytes=0-0")).await;
        assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes */0");
    }

    #[tokio::test]
    async fn other_methods_return_405() {
        let entry = memory_entry(ID, TOKEN, "movie.mp4", b"data");
        let app = app_with(entry);
        let uri = format!("/stream/{ID}/{TOKEN}");

        for method in ["POST", "PUT", "DELETE", "PATCH"] {
            let response = call(&app, method, &uri, None).await;
            assert_eq!(
                response.status(),
                StatusCode::METHOD_NOT_ALLOWED,
                "method {method}"
            );
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn streams_real_librqbit_file_stream_with_ranges() {
        use librqbit::spawn_utils::BlockingSpawner;
        use librqbit::{
            AddTorrent, AddTorrentOptions, CreateTorrentOptions, Session, SessionOptions,
            create_torrent,
        };

        let dir = tempfile::tempdir().expect("tempdir");
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let file_path = dir.path().join("movie.mp4");
        std::fs::write(&file_path, &data).expect("write media file");

        let spawner = BlockingSpawner::new(1);
        let torrent = create_torrent(
            &file_path,
            CreateTorrentOptions {
                name: None,
                trackers: Vec::new(),
                piece_length: Some(16 * 1024),
            },
            &spawner,
        )
        .await
        .expect("create torrent");
        let bytes = torrent.as_bytes().expect("serialize torrent");

        let session = Session::new_with_opts(
            dir.path().to_path_buf(),
            SessionOptions {
                dht: None,
                persistence: None,
                disable_upload: true,
                ..Default::default()
            },
        )
        .await
        .expect("local session");

        let handle = session
            .add_torrent(
                AddTorrent::from_bytes(bytes),
                Some(AddTorrentOptions {
                    overwrite: true,
                    output_folder: Some(dir.path().to_string_lossy().into_owned()),
                    ..Default::default()
                }),
            )
            .await
            .expect("add local torrent")
            .into_handle()
            .expect("handle");

        let entry = Arc::new(StreamEntry {
            id: ID.to_string(),
            info_hash: ID.to_string(),
            token: TOKEN.to_string(),
            file_index: 0,
            file_name: "movie.mp4".to_string(),
            file_len: data.len() as u64,
            backend: StreamBackend::Torrent(handle),
            name: Some("movie.mp4".to_string()),
            files: Vec::new(),
            selected_file: TorrentFileInfo {
                index: 0,
                name: "movie.mp4".to_string(),
                length: data.len() as u64,
                is_media: true,
                selected: true,
            },
            stream_url: String::new(),
            last_downloaded_bytes: std::sync::atomic::AtomicU64::new(0),
        });
        let app = app_with(entry);
        let uri = format!("/stream/{ID}/{TOKEN}");

        let response = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            call(&app, "GET", &uri, Some("bytes=1000-4999")),
        )
        .await
        .expect("range request timed out");
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            response.headers()[header::CONTENT_RANGE],
            format!("bytes 1000-4999/{}", data.len())
        );
        let body = body_bytes(response).await;
        assert_eq!(&body[..], &data[1000..5000]);

        let response = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            call(&app, "GET", &uri, None),
        )
        .await
        .expect("full request timed out");
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_bytes(response).await;
        assert_eq!(&body[..], &data[..]);
    }
}
