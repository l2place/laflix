//! Public `TorrentEngine` implementation.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use laflix_core::models::{
    TorrentFileInfo, TorrentOptions, TorrentState, TorrentStatus, TorrentStreamRequest,
};
use laflix_core::{LaflixError, Result};
use librqbit::api::TorrentIdOrHash;
use librqbit::limits::LimitsConfig;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, DhtSessionConfig, ListenerOptions,
    ManagedTorrent, Session, SessionOptions, TorrentStatsState,
};
use parking_lot::RwLock;
use tokio::net::TcpListener;
use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::bridge::{router as bridge_router, Registry, StreamBackend, StreamEntry};
use crate::hash::identity_from_request;
use crate::media::{derive_state, is_video_file_name, progress_fraction, select_file_index};

/// librqbit has no public knob for the metadata exchange; 30 seconds keeps a
/// stalled DHT/tracker lookup from pinning a `start` call forever.
const METADATA_TIMEOUT: Duration = Duration::from_secs(30);

/// BitTorrent streaming engine.
///
/// Owns one `librqbit::Session` and one localhost HTTP bridge. Dropping the
/// engine cancels the session and aborts the bridge task.
pub struct TorrentEngine {
    inner: Arc<EngineInner>,
}

struct EngineInner {
    session: Arc<Session>,
    download_dir: PathBuf,
    bridge_addr: SocketAddr,
    registry: Registry,
    bridge_abort: AbortHandle,
    cancellation_token: CancellationToken,
}

impl Drop for EngineInner {
    fn drop(&mut self) {
        self.cancellation_token.cancel();
        self.bridge_abort.abort();
    }
}

async fn wait_for_cancel(token: &Option<CancellationToken>) {
    match token {
        Some(token) => token.cancelled().await,
        None => std::future::pending::<()>().await,
    }
}

impl TorrentEngine {
    /// Starts a librqbit session (DHT on, persistence off, uploads disabled)
    /// and a localhost-only Axum bridge on an ephemeral port. `download_dir` is
    /// created if missing.
    pub async fn new(download_dir: PathBuf) -> Result<Self> {
        tokio::fs::create_dir_all(&download_dir)
            .await
            .map_err(|e| {
                LaflixError::Message(format!(
                    "failed to create torrent download directory {}: {e}",
                    download_dir.display()
                ))
            })?;

        let cancellation_token = CancellationToken::new();

        // - DHT is enabled with persistence disabled (no on-disk DHT state).
        // - Session persistence/fastresume is off (no .rqbit state files).
        // - Uploads are disabled at compile time (`disable-upload` feature in
        //   the workspace manifest) and at runtime via `disable_upload`.
        // - Listen on loopback with an ephemeral port: no admin rights, no
        //   UPnP/NAT-PMP, and no firewall-facing bind.
        // - Local service discovery is disabled to avoid multicast chatter.
        let session_options = SessionOptions {
            dht: Some(DhtSessionConfig {
                bootstrap_addrs: None,
                port: None,
                persistence: None,
            }),
            persistence: None,
            fastresume: false,
            listen: Some(ListenerOptions {
                listen_addr: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
                ..Default::default()
            }),
            disable_upload: true,
            disable_local_service_discovery: true,
            cancellation_token: Some(cancellation_token.clone()),
            ..Default::default()
        };

        let session = Session::new_with_opts(download_dir.clone(), session_options)
            .await
            .map_err(|e| {
                cancellation_token.cancel();
                LaflixError::Message(format!("failed to start torrent session: {e:#}"))
            })?;

        let registry: Registry = Arc::new(RwLock::new(HashMap::new()));

        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .await
            .map_err(|e| {
                cancellation_token.cancel();
                LaflixError::Message(format!("failed to bind localhost torrent bridge: {e}"))
            })?;
        let bridge_addr = listener.local_addr().map_err(|e| {
            cancellation_token.cancel();
            LaflixError::Message(format!(
                "failed to read localhost torrent bridge address: {e}"
            ))
        })?;

        let app = bridge_router(registry.clone());
        let join = tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, app).await {
                tracing::error!(%error, "LAFLIX torrent bridge server stopped");
            }
        });
        let bridge_abort = join.abort_handle();

        tracing::debug!(addr = %bridge_addr, "LAFLIX torrent bridge listening");

        Ok(Self {
            inner: Arc::new(EngineInner {
                session,
                download_dir,
                bridge_addr,
                registry,
                bridge_abort,
                cancellation_token,
            }),
        })
    }

    /// Always true once `new` succeeded.
    pub fn is_available(&self) -> bool {
        !self.inner.cancellation_token.is_cancelled()
    }

    /// Resolves metadata (list-only pass if needed), selects the media file
    /// (explicit file_index or largest video file), starts sequential download
    /// of only that file, registers the bridge URL and returns once the local
    /// stream URL is ready (does not wait for full download).
    pub async fn start(
        &self,
        req: TorrentStreamRequest,
        opts: TorrentOptions,
    ) -> Result<TorrentStatus> {
        self.start_cancellable(req, opts, None).await
    }

    /// Like [`Self::start`], but aborts promptly (cleaning up any partial
    /// registration) when `cancel` is cancelled — used by the UI when the user
    /// cancels a slow metadata fetch to pick another source.
    pub async fn start_cancellable(
        &self,
        req: TorrentStreamRequest,
        opts: TorrentOptions,
        cancel: Option<CancellationToken>,
    ) -> Result<TorrentStatus> {
        let identity = identity_from_request(&req)?;
        let id = identity.info_hash.clone();
        let is_cancelled = || cancel.as_ref().is_some_and(CancellationToken::is_cancelled);
        if is_cancelled() {
            return Err(LaflixError::Conflict("torrent start cancelled".into()));
        }

        // Restarting the same info hash replaces the previous entry/torrent.
        // Keep files on disk (cleanup=false) so a re-add can resume them.
        self.stop(&id, false).await?;

        // Per-start listen_port is a session-level setting; the session was
        // created in `new` with an ephemeral loopback listener and rebinding it
        // would tear down all active streams. Ignore gracefully with a log.
        if let Some(requested) = opts.listen_port {
            let actual = self.inner.session.listen_addr().map(|a| a.port());
            if actual != Some(requested) {
                tracing::debug!(
                    requested_port = requested,
                    actual_port = ?actual,
                    "listen_port is session-level and was fixed at engine creation; ignoring per-start value"
                );
            }
        }

        // Metadata-only pass: resolves the magnet via DHT/trackers/BEP 9 and
        // returns the parsed file list without starting a download.
        let list_options = AddTorrentOptions {
            list_only: true,
            ..Default::default()
        };
        let list_future = tokio::time::timeout(
            METADATA_TIMEOUT,
            self.inner.session.add_torrent(
                AddTorrent::from_url(identity.magnet.clone()),
                Some(list_options),
            ),
        );
        tokio::pin!(list_future);
        let list_result = tokio::select! {
            biased;
            _ = wait_for_cancel(&cancel) => {
                // Remove anything the aborted metadata pass may have registered.
                let _ = self.stop(&id, true).await;
                return Err(LaflixError::Conflict("torrent metadata fetch cancelled".into()));
            }
            res = &mut list_future => res,
        };

        let list = match list_result {
            Err(_) => {
                return Err(LaflixError::Timeout(format!(
                    "timed out after {}s fetching torrent metadata for {id}",
                    METADATA_TIMEOUT.as_secs()
                )));
            }
            Ok(Err(e)) => {
                return Err(LaflixError::Upstream(format!(
                    "failed to fetch torrent metadata for {id}: {e:#}"
                )));
            }
            Ok(Ok(AddTorrentResponse::ListOnly(list))) => list,
            Ok(Ok(_)) => {
                return Err(LaflixError::Upstream(
                    "torrent metadata resolution returned an unexpected response".to_string(),
                ));
            }
        };

        if list.info_hash.as_string() != id {
            return Err(LaflixError::Upstream(format!(
                "resolved info hash {} does not match requested {id}",
                list.info_hash.as_string()
            )));
        }

        // Build the public file list from validated metadata.
        let mut files: Vec<TorrentFileInfo> = Vec::new();
        for (index, details) in list.info.iter_file_details().enumerate() {
            let name = details.filename.to_vec().join("/");
            let is_media = is_video_file_name(&name);
            files.push(TorrentFileInfo {
                index,
                name,
                length: details.len,
                is_media,
                selected: false,
            });
        }

        let selected_index = select_file_index(&files, req.file_index)?;
        for file in &mut files {
            file.selected = file.index == selected_index;
        }
        let selected = files.get(selected_index).cloned().ok_or_else(|| {
            LaflixError::InvalidInput("selected file index out of range".to_string())
        })?;

        let name = list
            .info
            .name()
            .map(|n| n.into_owned())
            .or_else(|| identity.display_name.clone());

        // Per-torrent download cap (KiB/s -> bytes/s). `None` or 0 means no
        // per-torrent cap; the session-wide limiter set by
        // `set_download_limit` still applies on top (librqbit enforces both).
        let download_bps = opts
            .max_download_kbps
            .and_then(|kbps| NonZeroU32::new(kbps.saturating_mul(1024)));
        // Uploads stay disabled: upload_bps is always None and the session is
        // built with `disable_upload`. `opts.max_upload_kbps` is informational.
        let _ = opts.max_upload_kbps;
        let ratelimits = LimitsConfig {
            download_bps,
            upload_bps: None,
        };

        // librqbit 9.1 has no `sequential` flag on AddTorrentOptions. Ordering
        // comes from selecting only this file and from active `FileStream`s:
        // TorrentStreams prioritizes the next sequential pieces (32 MiB
        // lookahead) for open bridge streams, while file priorities cover the
        // pre-stream prefix.
        let add_options = AddTorrentOptions {
            paused: false,
            only_files: Some(vec![selected_index]),
            overwrite: true,
            list_only: false,
            ratelimits,
            ..Default::default()
        };

        if is_cancelled() {
            return Err(LaflixError::Conflict("torrent start cancelled".into()));
        }
        // Reuse bytes resolved by the list-only pass: no second metadata fetch.
        let add_result = self
            .inner
            .session
            .add_torrent(
                AddTorrent::TorrentFileBytes(list.torrent_bytes),
                Some(add_options),
            )
            .await
            .map_err(|e| LaflixError::Upstream(format!("failed to start torrent {id}: {e:#}")))?;
        let handle: Arc<ManagedTorrent> = match add_result {
            AddTorrentResponse::Added(_, handle)
            | AddTorrentResponse::AlreadyManaged(_, handle) => handle,
            AddTorrentResponse::ListOnly(_) => {
                return Err(LaflixError::Upstream(
                    "torrent was unexpectedly added in list-only mode".to_string(),
                ));
            }
        };
        if is_cancelled() {
            // The torrent is added to librqbit but not yet in our bridge
            // registry, so `stop()` would miss it. Delete by handle id.
            let _ = self
                .inner
                .session
                .delete(TorrentIdOrHash::Id(handle.id()), true)
                .await;
            return Err(LaflixError::Conflict("torrent start cancelled".into()));
        }

        let token = Uuid::new_v4().simple().to_string();
        let stream_url = format!("http://{}/stream/{}/{}", self.inner.bridge_addr, id, token);

        let entry = Arc::new(StreamEntry {
            id: id.clone(),
            info_hash: id.clone(),
            token,
            file_index: selected_index,
            file_name: selected.name.clone(),
            file_len: selected.length,
            backend: StreamBackend::Torrent(handle),
            name,
            files,
            selected_file: selected,
            stream_url,
            last_downloaded_bytes: std::sync::atomic::AtomicU64::new(0),
        });

        // Replace any stale entry for the same normalized id.
        self.inner
            .registry
            .write()
            .insert(id.clone(), Arc::clone(&entry));

        Ok(build_status(&entry))
    }

    /// Live status for a registered torrent, or `None` if unknown/stopped.
    pub async fn status(&self, id: &str) -> Result<Option<TorrentStatus>> {
        let entry = {
            let registry = self.inner.registry.read();
            registry.get(id).cloned()
        };
        Ok(entry.map(|entry| build_status(&entry)))
    }

    /// Live statuses for every registered torrent (sorted by id for stable output).
    pub async fn list(&self) -> Vec<TorrentStatus> {
        let mut entries: Vec<Arc<StreamEntry>> = {
            let registry = self.inner.registry.read();
            registry.values().cloned().collect()
        };
        entries.sort_by(|a, b| a.id.cmp(&b.id));
        entries.iter().map(|entry| build_status(entry)).collect()
    }

    /// Stops the torrent; `cleanup` removes partial files written by LAFLIX.
    /// Idempotent: stopping an unknown/already-stopped id returns `Ok(())`.
    pub async fn stop(&self, id: &str, cleanup: bool) -> Result<()> {
        let entry = { self.inner.registry.write().remove(id) };
        let Some(entry) = entry else {
            return Ok(());
        };

        let Some(handle) = entry.torrent_handle() else {
            return Ok(());
        };

        // If the session already dropped this torrent (e.g. concurrent stop),
        // consider the stop successful.
        if self
            .inner
            .session
            .get(TorrentIdOrHash::Id(handle.id()))
            .is_none()
        {
            return Ok(());
        }

        // Cleanup is restricted to files whose torrent output folder is inside
        // the engine's download_dir. `session.delete(..., true)` removes the
        // torrent's files and its empty subfolder through librqbit's storage.
        let output_folder = handle.output_folder();
        let allow_cleanup = cleanup && output_folder.starts_with(&self.inner.download_dir);
        if cleanup && !allow_cleanup {
            tracing::warn!(
                id,
                output_folder = %output_folder.display(),
                download_dir = %self.inner.download_dir.display(),
                "refusing torrent file cleanup outside download directory"
            );
        }

        self.inner
            .session
            .delete(TorrentIdOrHash::Id(handle.id()), allow_cleanup)
            .await
            .map_err(|e| LaflixError::Upstream(format!("failed to remove torrent {id}: {e:#}")))?;
        Ok(())
    }

    /// Stops every registered torrent. Attempts all entries and returns the
    /// first error, if any.
    pub async fn stop_all(&self, cleanup: bool) -> Result<()> {
        let ids: Vec<String> = {
            let registry = self.inner.registry.read();
            registry.keys().cloned().collect()
        };
        let mut first_error: Option<LaflixError> = None;
        for id in ids {
            if let Err(error) = self.stop(&id, cleanup).await {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Applies a download cap (KiB/s) to the session limiter, which librqbit
    /// checks live on every download request (active and future torrents).
    /// `None` (or `Some(0)`) clears the session-wide cap. Upload limits are
    /// never touched: uploads stay disabled.
    pub async fn set_download_limit(&self, kbps: Option<u32>) -> Result<()> {
        let bps = kbps.and_then(|value| NonZeroU32::new(value.saturating_mul(1024)));
        self.inner.session.ratelimits.set_download_bps(bps);
        Ok(())
    }
}

/// Build a `TorrentStatus` snapshot from the managed torrent's live stats.
fn build_status(entry: &StreamEntry) -> TorrentStatus {
    let Some(handle) = entry.torrent_handle() else {
        return TorrentStatus {
            id: entry.id.clone(),
            info_hash: entry.info_hash.clone(),
            name: entry.name.clone(),
            state: TorrentState::Downloading,
            files: entry.files.clone(),
            selected_file: Some(entry.selected_file.clone()),
            total_bytes: entry.file_len,
            downloaded_bytes: 0,
            progress: 0.0,
            download_speed_bps: 0,
            upload_speed_bps: 0,
            peers: None,
            stream_url: Some(entry.stream_url.clone()),
            error: None,
        };
    };

    let stats = handle.stats();
    let observed = stats.file_progress.get(entry.file_index).copied();
    let downloaded = match observed {
        Some(bytes) => {
            entry.last_downloaded_bytes.store(bytes, Ordering::Relaxed);
            bytes
        }
        None => entry.last_downloaded_bytes.load(Ordering::Relaxed),
    };
    let downloaded = downloaded.min(entry.file_len);
    let complete = entry.file_len == 0 || downloaded >= entry.file_len || stats.finished;
    let state = derive_state(&stats.state, complete);

    let error = if matches!(stats.state, TorrentStatsState::Error) {
        Some(
            stats
                .error
                .clone()
                .unwrap_or_else(|| "torrent entered an error state".to_string()),
        )
    } else {
        None
    };

    let download_speed_bps = if matches!(state, TorrentState::Downloading) {
        stats
            .live
            .as_ref()
            .map(|live| live.download_speed.as_bytes())
            .unwrap_or(0)
    } else {
        0
    };
    let peers = stats
        .live
        .as_ref()
        .map(|live| live.snapshot.peer_stats.live);

    TorrentStatus {
        id: entry.id.clone(),
        info_hash: entry.info_hash.clone(),
        name: handle.name().or_else(|| entry.name.clone()),
        state,
        files: entry.files.clone(),
        selected_file: Some(entry.selected_file.clone()),
        total_bytes: entry.file_len,
        downloaded_bytes: downloaded,
        progress: progress_fraction(downloaded, entry.file_len),
        download_speed_bps,
        // Uploads are disabled by feature and session option; never report upload traffic.
        upload_speed_bps: 0,
        peers,
        stream_url: Some(entry.stream_url.clone()),
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_options() -> TorrentOptions {
        TorrentOptions {
            max_download_kbps: None,
            max_upload_kbps: 0,
            listen_port: None,
            piece_deadline_ms: 0,
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn engine_starts_and_stops_cleanly_without_network() {
        let dir = tempfile::tempdir().expect("tempdir");
        let engine = TorrentEngine::new(dir.path().to_path_buf())
            .await
            .expect("engine starts");

        assert!(engine.is_available());
        assert!(engine.status("missing").await.expect("status").is_none());
        assert!(engine.list().await.is_empty());
        engine.stop("missing", true).await.expect("idempotent stop");
        engine
            .stop("missing", false)
            .await
            .expect("idempotent stop");
        engine.stop_all(true).await.expect("stop_all empty");
        engine
            .set_download_limit(Some(512))
            .await
            .expect("limit set");
        engine.set_download_limit(None).await.expect("limit clear");
        engine
            .set_download_limit(Some(0))
            .await
            .expect("zero clears");

        // Invalid requests fail before touching the network.
        let err = engine
            .start(
                TorrentStreamRequest {
                    magnet: None,
                    info_hash: None,
                    file_index: None,
                },
                empty_options(),
            )
            .await
            .unwrap_err();
        assert!(matches!(err, LaflixError::InvalidInput(_)));

        let err = engine
            .start(
                TorrentStreamRequest {
                    magnet: Some("not a magnet".to_string()),
                    info_hash: None,
                    file_index: None,
                },
                empty_options(),
            )
            .await
            .unwrap_err();
        assert!(matches!(err, LaflixError::InvalidInput(_)));

        let err = engine
            .start(
                TorrentStreamRequest {
                    magnet: None,
                    info_hash: Some("zzzz".to_string()),
                    file_index: None,
                },
                empty_options(),
            )
            .await
            .unwrap_err();
        assert!(matches!(err, LaflixError::InvalidInput(_)));

        drop(engine);
        assert!(LaflixError::InvalidInput("x".into()).code() == "invalid_input");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn status_list_and_stop_use_the_registry() {
        use crate::bridge::StreamBackend;

        let dir = tempfile::tempdir().expect("tempdir");
        let engine = TorrentEngine::new(dir.path().to_path_buf())
            .await
            .expect("engine starts");

        let make_entry = |id: &str, token: &str, name: &str| {
            let file = TorrentFileInfo {
                index: 0,
                name: name.to_string(),
                length: 100,
                is_media: true,
                selected: true,
            };
            Arc::new(StreamEntry {
                id: id.to_string(),
                info_hash: id.to_string(),
                token: token.to_string(),
                file_index: 0,
                file_name: name.to_string(),
                file_len: 100,
                backend: StreamBackend::Memory(Arc::new(vec![0u8; 100])),
                name: Some("Registry Test".to_string()),
                files: vec![file.clone()],
                selected_file: file,
                stream_url: format!("http://127.0.0.1:1/stream/{id}/{token}"),
                last_downloaded_bytes: std::sync::atomic::AtomicU64::new(0),
            })
        };

        let id_a = "1111111111111111111111111111111111111111";
        let id_b = "2222222222222222222222222222222222222222";
        {
            let mut guard = engine.inner.registry.write();
            guard.insert(
                id_a.to_string(),
                make_entry(id_a, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "a.mp4"),
            );
            guard.insert(
                id_b.to_string(),
                make_entry(id_b, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "b.mkv"),
            );
        }

        let status = engine.status(id_a).await.expect("status").expect("present");
        assert_eq!(status.id, id_a);
        assert_eq!(status.info_hash, id_a);
        assert_eq!(status.state, TorrentState::Downloading);
        assert_eq!(status.total_bytes, 100);
        assert_eq!(status.downloaded_bytes, 0);
        assert_eq!(status.progress, 0.0);
        assert_eq!(status.upload_speed_bps, 0);
        assert!(status.selected_file.is_some());
        assert!(status.files[0].selected);
        assert_eq!(
            status.stream_url.as_deref(),
            Some("http://127.0.0.1:1/stream/1111111111111111111111111111111111111111/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );

        let listed = engine.list().await;
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, id_a);
        assert_eq!(listed[1].id, id_b);

        engine.stop(id_a, true).await.expect("stop a");
        assert!(engine.status(id_a).await.expect("status").is_none());
        assert_eq!(engine.list().await.len(), 1);
        engine.stop(id_a, true).await.expect("idempotent stop");

        engine.stop_all(false).await.expect("stop_all");
        assert!(engine.list().await.is_empty());
    }
}
