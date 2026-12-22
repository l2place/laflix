//! mpv process + JSON IPC engine.
//!
//! One [`MpvEngine`] owns one mpv child process and one dedicated IPC endpoint
//! (Windows named pipe `\\.\pipe\laflix-mpv-<uuid>` or a Unix socket in the
//! temp directory). A background reader task consumes newline-delimited JSON
//! replies/events; callers send commands through `command`/`load`/`set_property`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use laflix_core::{LaflixError, Result};
use parking_lot::{Mutex as SyncMutex, RwLock};
use serde_json::{json, Value};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::Child;
use tokio::sync::{broadcast, oneshot, Mutex as AsyncMutex};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout, Instant};
use uuid::Uuid;

use crate::types::{MpvEvent, MpvLoadOptions, MpvSnapshot};
use crate::{
    apply_demuxer_cache_state, apply_end_file, apply_property_change, build_load_args,
    format_http_headers, initial_snapshot, reset_for_load, MAX_LINE_BYTES,
};

const EVENT_CHANNEL_CAPACITY: usize = 64;
const IPC_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const CONNECT_RETRY_INTERVAL: Duration = Duration::from_millis(50);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
const LOAD_COMMAND_TIMEOUT: Duration = Duration::from_secs(5);
const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);
const QUIT_REPLY_TIMEOUT: Duration = Duration::from_millis(750);
const READER_EXIT_WAIT: Duration = Duration::from_millis(500);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Properties observed once the handshake succeeds. Observe ids are the
/// 1-based positions in this list; `observe_names` mirrors the mapping.
const OBSERVED_PROPERTIES: &[&str] = &[
    "time-pos",
    "duration",
    "pause",
    "volume",
    "mute",
    "speed",
    "fullscreen",
    "track-list",
    "current-tracks/audio",
    "current-tracks/sub",
    "current-tracks/video",
    "width",
    "height",
    "demuxer-cache-time",
    "frame-drop-count",
    "video-aspect-override",
    "eof-reached",
    "idle-active",
    "core-idle",
    "path",
    "media-title",
    "video-format",
    "audio-codec-name",
    "container-fps",
    "estimated-vf-fps",
    "display-sync-active",
    "audio-params",
    "video-params",
    "file-size",
    "hwdec-current",
];

type BoxRead = Box<dyn AsyncRead + Send + Unpin>;
type BoxWrite = Box<dyn AsyncWrite + Send + Unpin>;

/// Outcome of a pending IPC request delivered from the reader task.
#[derive(Debug)]
enum ReplyError {
    /// mpv replied with an error string.
    Mpv(String),
    /// The engine exited (or was shut down) before replying.
    Exited(String),
}

type PendingReply = std::result::Result<Value, ReplyError>;

/// Internal command failure, richer than [`LaflixError`] so callers like
/// `load` can treat an mpv-level rejection differently from a dead transport.
#[derive(Debug)]
enum CmdError {
    Mpv(String),
    Exited(String),
    NotAlive,
    Write(String),
    Timeout(String),
}

impl CmdError {
    fn into_laflix(self) -> LaflixError {
        match self {
            CmdError::Mpv(message) => LaflixError::Upstream(format!("mpv error: {message}")),
            CmdError::Exited(reason) => LaflixError::Upstream(reason),
            CmdError::NotAlive => LaflixError::Unavailable("mpv engine is not running".into()),
            CmdError::Write(message) => LaflixError::Io(message),
            CmdError::Timeout(message) => LaflixError::Timeout(message),
        }
    }
}

/// A running mpv playback engine bound to a private IPC endpoint.
pub struct MpvEngine {
    binary: PathBuf,
    endpoint: String,
    child: AsyncMutex<Option<Child>>,
    writer: AsyncMutex<BoxWrite>,
    pending: SyncMutex<HashMap<u64, oneshot::Sender<PendingReply>>>,
    next_request_id: AtomicU64,
    state: RwLock<MpvSnapshot>,
    events: broadcast::Sender<MpvEvent>,
    alive: AtomicBool,
    exiting: AtomicBool,
    shut_down: AtomicBool,
    observe_names: HashMap<u64, String>,
    reader: SyncMutex<Option<JoinHandle<()>>>,
}

impl MpvEngine {
    /// Spawn mpv with a dedicated IPC endpoint, connect to it, run the
    /// `get_version` handshake and start observing playback properties.
    ///
    /// Returns only once the IPC handshake succeeded; on any startup failure
    /// the child process is killed and an error is returned.
    pub async fn spawn(binary: PathBuf) -> Result<Arc<MpvEngine>> {
        #[cfg(not(any(windows, unix)))]
        {
            let _ = binary;
            return Err(LaflixError::Unsupported(
                "mpv IPC is not supported on this platform".into(),
            ));
        }

        #[cfg(any(windows, unix))]
        {
            let endpoint = make_endpoint();
            let mut command = tokio::process::Command::new(&binary);
            command.args(build_spawn_args(&endpoint));
            command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            command.kill_on_drop(true);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                command.as_std_mut().creation_flags(CREATE_NO_WINDOW);
            }

            let mut child = command
                .spawn()
                .map_err(|err| map_spawn_error(&binary, err))?;
            let (reader, writer) = match connect_with_retry(&endpoint, &mut child).await {
                Ok(pair) => pair,
                Err(err) => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    return Err(err);
                }
            };

            let engine = Self::from_streams(binary, endpoint, reader, writer, Some(child)).await;
            if let Err(err) = engine.handshake().await {
                engine.shutdown().await;
                return Err(err);
            }
            Ok(engine)
        }
    }

    /// Current snapshot of mpv state.
    pub fn snapshot(&self) -> MpvSnapshot {
        self.state.read().clone()
    }

    /// Subscribe to playback lifecycle events. Capacity is 64; a slow receiver
    /// observes `RecvError::Lagged` without affecting the engine.
    pub fn subscribe(&self) -> broadcast::Receiver<MpvEvent> {
        self.events.subscribe()
    }

    /// True while the IPC connection is open and the engine is usable.
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Path of the mpv executable this engine was spawned with.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// IPC endpoint (named pipe path or Unix socket path) bound to this engine.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Start playback of `url` replacing the current playlist entry, then
    /// apply per-load options (subtitle scale, HTTP headers, languages,
    /// external subtitle files).
    pub async fn load(&self, url: &str, opts: MpvLoadOptions) -> Result<()> {
        validate_load_url(url)?;
        for (path, _, _) in &opts.subtitle_files {
            if path.as_os_str().is_empty() {
                return Err(LaflixError::InvalidInput(
                    "subtitle file path must not be empty".into(),
                ));
            }
        }
        let result = self.load_inner(url, &opts).await;
        if let Err(err) = &result {
            self.state.write().last_error = Some(err.to_string());
        }
        result
    }

    /// Send an arbitrary mpv command and return its `data` field (or null).
    /// Reply timeout is 10 seconds.
    pub async fn command(&self, cmd: &[Value]) -> Result<Value> {
        if cmd.is_empty() {
            return Err(LaflixError::InvalidInput(
                "mpv command must not be empty".into(),
            ));
        }
        self.send_request(cmd, COMMAND_TIMEOUT)
            .await
            .map_err(CmdError::into_laflix)
    }

    /// Set an mpv property through `["set_property", name, value]`.
    pub async fn set_property(&self, name: &str, value: Value) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().any(|c| c.is_control()) {
            return Err(LaflixError::InvalidInput(format!(
                "invalid mpv property name: {name:?}"
            )));
        }
        let cmd = [json!("set_property"), json!(name), value];
        self.send_request(&cmd, COMMAND_TIMEOUT)
            .await
            .map(|_| ())
            .map_err(CmdError::into_laflix)
    }

    /// Gracefully quit mpv (`quit` command, reply errors ignored), wait up to
    /// 2 s for the process to exit, then kill it. Idempotent.
    pub async fn shutdown(&self) {
        if self.shut_down.swap(true, Ordering::SeqCst) {
            return;
        }

        if self.alive.load(Ordering::SeqCst) {
            let _ = timeout(
                QUIT_REPLY_TIMEOUT,
                self.send_request(&[json!("quit")], QUIT_REPLY_TIMEOUT),
            )
            .await;
        }

        let mut child = self.child.lock().await.take();
        if let Some(child) = child.as_mut() {
            let deadline = Instant::now() + SHUTDOWN_GRACE;
            let mut exited = false;
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => {
                        exited = true;
                        break;
                    }
                    Ok(None) => {
                        if Instant::now() >= deadline {
                            break;
                        }
                        sleep(Duration::from_millis(25)).await;
                    }
                    Err(_) => break,
                }
            }
            if !exited {
                let _ = child.kill().await;
                let _ = child.wait().await;
            }
        }

        let handle = self.reader.lock().take();
        if let Some(mut handle) = handle {
            if timeout(READER_EXIT_WAIT, &mut handle).await.is_err() {
                handle.abort();
            }
        }

        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(&self.endpoint);
        }

        self.finalize_exit("mpv shut down");
    }

    /// Extra convenience beyond the contract: query mpv's
    /// `demuxer-cache-state` on demand and fold `fw-bytes` / `cache-duration`
    /// into the snapshot stats. Cheap enough to poll between snapshot reads.
    pub async fn refresh_stats(&self) -> Result<()> {
        let data = self
            .command(&[json!("get_property"), json!("demuxer-cache-state")])
            .await?;
        apply_demuxer_cache_state(&mut self.state.write(), &data);
        Ok(())
    }

    async fn from_streams(
        binary: PathBuf,
        endpoint: String,
        reader: BoxRead,
        writer: BoxWrite,
        child: Option<Child>,
    ) -> Arc<MpvEngine> {
        let (events, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        let mut observe_names = HashMap::with_capacity(OBSERVED_PROPERTIES.len());
        for (index, name) in OBSERVED_PROPERTIES.iter().enumerate() {
            observe_names.insert((index + 1) as u64, (*name).to_string());
        }
        let engine = Arc::new(MpvEngine {
            binary,
            endpoint,
            child: AsyncMutex::new(child),
            writer: AsyncMutex::new(writer),
            pending: SyncMutex::new(HashMap::new()),
            next_request_id: AtomicU64::new(1),
            state: RwLock::new(initial_snapshot()),
            events,
            alive: AtomicBool::new(true),
            exiting: AtomicBool::new(false),
            shut_down: AtomicBool::new(false),
            observe_names,
            reader: SyncMutex::new(None),
        });
        let weak = Arc::downgrade(&engine);
        let handle = tokio::spawn(reader_loop(reader, weak));
        *engine.reader.lock() = Some(handle);
        engine
    }

    async fn handshake(&self) -> Result<()> {
        self.send_request(&[json!("get_version")], HANDSHAKE_TIMEOUT)
            .await
            .map_err(|err| {
                LaflixError::Upstream(format!(
                    "mpv IPC handshake failed: {}",
                    err.into_laflix()
                ))
            })?;

        for (index, name) in OBSERVED_PROPERTIES.iter().enumerate() {
            let observe_id = (index + 1) as u64;
            let cmd = [
                json!("observe_property"),
                json!(observe_id),
                json!(name),
            ];
            match self.send_request(&cmd, HANDSHAKE_TIMEOUT).await {
                Ok(_) => {}
                // Older mpv builds may not know a property; keep the rest.
                Err(CmdError::Mpv(message)) => {
                    tracing::debug!(property = name, error = %message, "mpv rejected property observation");
                }
                Err(CmdError::Timeout(message)) => {
                    tracing::warn!(property = name, "timed out observing mpv property: {message}");
                }
                Err(other) => return Err(other.into_laflix()),
            }
        }
        Ok(())
    }

    async fn set_property_inner(
        &self,
        name: &str,
        value: Value,
        timeout_duration: Duration,
    ) -> std::result::Result<(), CmdError> {
        let cmd = [json!("set_property"), json!(name), value];
        self.send_request(&cmd, timeout_duration)
            .await
            .map(|_| ())
    }

    async fn load_inner(&self, url: &str, opts: &MpvLoadOptions) -> Result<()> {
        let args = build_load_args(url, opts);
        self.send_request(&args, LOAD_COMMAND_TIMEOUT)
            .await
            .map_err(CmdError::into_laflix)?;

        // mpv accepted the loadfile command: reset per-file state immediately
        // instead of waiting for asynchronous events.
        reset_for_load(&mut self.state.write(), opts.start_seconds);

        let scale = opts
            .subtitle_scale
            .map(|percent| f64::from(percent) / 100.0)
            .unwrap_or(1.0);
        self.set_property_inner("sub-scale", json!(scale), LOAD_COMMAND_TIMEOUT)
            .await
            .map_err(CmdError::into_laflix)?;

        let headers = format_http_headers(&opts.http_headers);
        self.set_property_inner("http-header-fields", json!(headers), LOAD_COMMAND_TIMEOUT)
            .await
            .map_err(CmdError::into_laflix)?;

        let audio_language = normalize_language(opts.audio_language.as_deref()).unwrap_or("");
        self.set_property_inner("alang", json!(audio_language), LOAD_COMMAND_TIMEOUT)
            .await
            .map_err(CmdError::into_laflix)?;

        let subtitle_language = normalize_language(opts.subtitle_language.as_deref());
        self.set_property_inner(
            "slang",
            json!(subtitle_language.unwrap_or("")),
            LOAD_COMMAND_TIMEOUT,
        )
        .await
        .map_err(CmdError::into_laflix)?;

        // No subtitle request => explicitly disable subtitle selection; a
        // requested language lets mpv auto-select the matching built-in track.
        let sid = if subtitle_language.is_some() {
            "auto"
        } else {
            "no"
        };
        self.set_property_inner("sid", json!(sid), LOAD_COMMAND_TIMEOUT)
            .await
            .map_err(CmdError::into_laflix)?;

        for (path, lang, title) in &opts.subtitle_files {
            // Tuple layout is (path, lang, title); mpv's argument order is
            // `sub-add <url> auto <title> <lang>`.
            let cmd = [
                json!("sub-add"),
                json!(path.to_string_lossy()),
                json!("auto"),
                json!(title),
                json!(lang),
            ];
            match self.send_request(&cmd, LOAD_COMMAND_TIMEOUT).await {
                Ok(_) => {}
                Err(CmdError::Mpv(message)) => {
                    tracing::warn!(
                        subtitle = %path.display(),
                        error = %message,
                        "mpv rejected external subtitle"
                    );
                }
                Err(other) => return Err(other.into_laflix()),
            }
        }

        Ok(())
    }

    async fn send_request(
        &self,
        command: &[Value],
        timeout_duration: Duration,
    ) -> std::result::Result<Value, CmdError> {
        if !self.alive.load(Ordering::SeqCst) {
            return Err(CmdError::NotAlive);
        }

        let request_id = self.next_request_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().insert(request_id, tx);

        let payload = json!({ "command": command, "request_id": request_id });
        let mut line = match serde_json::to_vec(&payload) {
            Ok(bytes) => bytes,
            Err(err) => {
                self.pending.lock().remove(&request_id);
                return Err(CmdError::Write(format!(
                    "failed to encode mpv command: {err}"
                )));
            }
        };
        line.push(b'\n');

        let write_result = timeout(timeout_duration, async {
            let mut writer = self.writer.lock().await;
            writer.write_all(&line).await
        })
        .await;
        match write_result {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                self.pending.lock().remove(&request_id);
                return Err(CmdError::Write(format!(
                    "failed to write to mpv IPC: {err}"
                )));
            }
            Err(_) => {
                self.pending.lock().remove(&request_id);
                return Err(CmdError::Timeout(format!(
                    "timed out writing to mpv IPC after {} ms",
                    timeout_duration.as_millis()
                )));
            }
        }

        match timeout(timeout_duration, rx).await {
            Ok(Ok(Ok(data))) => Ok(data),
            Ok(Ok(Err(ReplyError::Mpv(message)))) => Err(CmdError::Mpv(message)),
            Ok(Ok(Err(ReplyError::Exited(reason)))) => Err(CmdError::Exited(reason)),
            Ok(Err(_)) => Err(CmdError::Exited("mpv exited before replying".into())),
            Err(_) => {
                self.pending.lock().remove(&request_id);
                Err(CmdError::Timeout(format!(
                    "mpv command timed out after {} ms",
                    timeout_duration.as_millis()
                )))
            }
        }
    }

    fn handle_line(&self, line: &[u8]) {
        let message: Value = match serde_json::from_slice(line) {
            Ok(value) => value,
            Err(err) => {
                tracing::warn!(error = %err, "ignoring malformed mpv IPC message");
                return;
            }
        };

        if let Some(request_id) = message.get("request_id").and_then(Value::as_u64) {
            let waiter = self.pending.lock().remove(&request_id);
            if let Some(tx) = waiter {
                let reply = match message.get("error").and_then(Value::as_str) {
                    Some("success") | None => {
                        Ok(message.get("data").cloned().unwrap_or(Value::Null))
                    }
                    Some(err) => Err(ReplyError::Mpv(err.to_string())),
                };
                let _ = tx.send(reply);
            } else {
                tracing::debug!(request_id, "mpv reply with no pending request");
            }
            return;
        }

        let Some(event) = message.get("event").and_then(Value::as_str) else {
            return;
        };
        match event {
            "property-change" => {
                let name = message
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| {
                        message
                            .get("id")
                            .and_then(Value::as_u64)
                            .and_then(|id| self.observe_names.get(&id).cloned())
                    });
                if let Some(name) = name {
                    apply_property_change(
                        &mut self.state.write(),
                        &name,
                        message.get("data"),
                    );
                }
            }
            "file-loaded" => {
                self.state.write().ended = false;
                let _ = self.events.send(MpvEvent::FileLoaded);
            }
            "end-file" => {
                let reason = message
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string();
                let file_error = message.get("file_error").and_then(Value::as_str);
                let error_message = {
                    let mut state = self.state.write();
                    apply_end_file(&mut state, &reason, file_error)
                };
                let _ = self.events.send(MpvEvent::Ended { reason });
                if let Some(error) = error_message {
                    let _ = self.events.send(MpvEvent::Error(error));
                }
            }
            _ => {}
        }
    }

    fn finalize_exit(&self, reason: &str) {
        if self.exiting.swap(true, Ordering::SeqCst) {
            return;
        }
        self.alive.store(false, Ordering::SeqCst);
        self.state.write().alive = false;

        let waiters: Vec<oneshot::Sender<PendingReply>> = {
            let mut pending = self.pending.lock();
            pending.drain().map(|(_, tx)| tx).collect()
        };
        for tx in waiters {
            let _ = tx.send(Err(ReplyError::Exited(reason.to_string())));
        }
        let _ = self.events.send(MpvEvent::Exited);
    }
}

fn validate_load_url(url: &str) -> Result<()> {
    if url.trim().is_empty() {
        return Err(LaflixError::InvalidInput(
            "media url must not be empty".into(),
        ));
    }
    if url.chars().any(|c| c.is_control()) {
        return Err(LaflixError::InvalidInput(
            "media url contains control characters".into(),
        ));
    }
    Ok(())
}

fn normalize_language(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

fn map_spawn_error(binary: &Path, err: std::io::Error) -> LaflixError {
    match err.kind() {
        std::io::ErrorKind::NotFound => {
            LaflixError::NotFound(format!("mpv binary not found: {}", binary.display()))
        }
        std::io::ErrorKind::PermissionDenied => LaflixError::PermissionDenied(format!(
            "cannot execute mpv binary {}: {err}",
            binary.display()
        )),
        _ => LaflixError::Io(format!(
            "failed to spawn mpv {}: {err}",
            binary.display()
        )),
    }
}

/// Full mpv command-line arguments (without argv[0]). Deliberately no
/// `--no-config`: the user's mpv config is respected, explicit CLI options win.
pub fn build_spawn_args(endpoint: &str) -> Vec<String> {
    vec![
        "--idle=yes".to_string(),
        "--no-terminal".to_string(),
        "--force-window=yes".to_string(),
        "--keep-open=no".to_string(),
        format!("--input-ipc-server={endpoint}"),
        "--osd-level=0".to_string(),
        "--osc=no".to_string(),
        "--save-position-on-quit=no".to_string(),
        "--resume-playback=no".to_string(),
        "--load-scripts=no".to_string(),
        "--msg-level=all=warn".to_string(),
        "--user-agent=LAFLIX/0.1".to_string(),
        "--hwdec=auto-safe".to_string(),
        "--cursor-autohide=1000".to_string(),
        "--input-default-bindings=yes".to_string(),
    ]
}

/// Dedicated IPC endpoint for one engine instance.
pub fn make_endpoint() -> String {
    let id = Uuid::new_v4().simple().to_string();
    #[cfg(windows)]
    {
        format!(r"\\.\pipe\laflix-mpv-{id}")
    }
    #[cfg(unix)]
    {
        std::env::temp_dir()
            .join(format!("laflix-mpv-{id}.sock"))
            .to_string_lossy()
            .into_owned()
    }
    #[cfg(not(any(windows, unix)))]
    {
        format!("laflix-mpv-{id}")
    }
}

async fn connect_with_retry(
    endpoint: &str,
    child: &mut Child,
) -> Result<(BoxRead, BoxWrite)> {
    let deadline = Instant::now() + IPC_CONNECT_TIMEOUT;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(LaflixError::Upstream(format!(
                "mpv exited before its IPC endpoint came up ({status})"
            )));
        }
        match try_connect(endpoint).await {
            Ok(pair) => return Ok(pair),
            Err(err) => {
                if Instant::now() >= deadline {
                    return Err(LaflixError::Timeout(format!(
                        "timed out connecting to mpv IPC endpoint {endpoint}: {err}"
                    )));
                }
                tracing::debug!(error = %err, "mpv IPC endpoint not ready yet");
            }
        }
        sleep(CONNECT_RETRY_INTERVAL).await;
    }
}

#[cfg(windows)]
async fn try_connect(endpoint: &str) -> std::io::Result<(BoxRead, BoxWrite)> {
    use tokio::net::windows::named_pipe::ClientOptions;
    // While mpv is starting the pipe may not exist yet or be busy
    // (ERROR_PIPE_BUSY); the caller retries until the deadline.
    let client = ClientOptions::new().open(endpoint)?;
    let (reader, writer) = tokio::io::split(client);
    Ok((Box::new(reader), Box::new(writer)))
}

#[cfg(unix)]
async fn try_connect(endpoint: &str) -> std::io::Result<(BoxRead, BoxWrite)> {
    let stream = tokio::net::UnixStream::connect(endpoint).await?;
    let (reader, writer) = stream.into_split();
    Ok((Box::new(reader), Box::new(writer)))
}

#[cfg(not(any(windows, unix)))]
async fn try_connect(_endpoint: &str) -> std::io::Result<(BoxRead, BoxWrite)> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "mpv IPC is not supported on this platform",
    ))
}

async fn reader_loop(reader: BoxRead, weak: Weak<MpvEngine>) {
    let mut reader = BufReader::new(reader);
    let mut line: Vec<u8> = Vec::new();
    loop {
        line.clear();
        match read_capped_line(&mut reader, &mut line).await {
            Ok(true) => {
                if let Some(engine) = weak.upgrade() {
                    engine.handle_line(&line);
                } else {
                    break;
                }
            }
            Ok(false) => break,
            Err(err) => {
                tracing::debug!(error = %err, "mpv IPC read failed");
                break;
            }
        }
    }
    if let Some(engine) = weak.upgrade() {
        engine.finalize_exit("mpv exited");
    }
}

/// Read one newline-terminated message into `out`, failing if a single line
/// would exceed [`MAX_LINE_BYTES`]. Returns `Ok(false)` on EOF.
async fn read_capped_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    out: &mut Vec<u8>,
) -> std::io::Result<bool> {
    loop {
        let (found_newline, consumed) = {
            let available = reader.fill_buf().await?;
            if available.is_empty() {
                return Ok(false);
            }
            let (consume, found) = match available.iter().position(|&byte| byte == b'\n') {
                Some(position) => (position + 1, true),
                None => (available.len(), false),
            };
            if out.len() + consume > MAX_LINE_BYTES {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "mpv IPC message exceeds line cap",
                ));
            }
            out.extend_from_slice(&available[..consume]);
            (found, consume)
        };
        reader.consume(consumed);
        if found_newline {
            return Ok(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::MpvEvent;
    use laflix_core::models::MediaTrack;
    use tokio::io::{DuplexStream, ReadHalf, WriteHalf};

    const TEST_TIMEOUT: Duration = Duration::from_secs(2);

    struct TestHarness {
        engine: Arc<MpvEngine>,
        server_read: BufReader<ReadHalf<DuplexStream>>,
        server_write: WriteHalf<DuplexStream>,
    }

    async fn test_harness() -> TestHarness {
        let (client, server) = tokio::io::duplex(256 * 1024);
        let (client_read, client_write) = tokio::io::split(client);
        let engine = MpvEngine::from_streams(
            PathBuf::from("mpv"),
            "test-endpoint".to_string(),
            Box::new(client_read),
            Box::new(client_write),
            None,
        )
        .await;
        let (server_read, server_write) = tokio::io::split(server);
        TestHarness {
            engine,
            server_read: BufReader::new(server_read),
            server_write,
        }
    }

    impl TestHarness {
        async fn read_request(&mut self) -> Value {
            let mut line = String::new();
            let read = timeout(TEST_TIMEOUT, self.server_read.read_line(&mut line))
                .await
                .expect("timed out reading client request")
                .expect("read client request");
            assert!(read > 0, "client closed before sending a request");
            serde_json::from_str(&line).expect("client request is JSON")
        }

        async fn write_json(&mut self, value: &Value) {
            let mut line = serde_json::to_vec(value).unwrap();
            line.push(b'\n');
            self.server_write
                .write_all(&line)
                .await
                .expect("write server line");
        }

        async fn reply_ok(&mut self, request_id: u64, data: Value) {
            self.write_json(&json!({
                "request_id": request_id,
                "error": "success",
                "data": data
            }))
            .await;
        }

        async fn reply_error(&mut self, request_id: u64, error: &str) {
            self.write_json(&json!({
                "request_id": request_id,
                "error": error
            }))
            .await;
        }
    }

    async fn wait_until(condition: impl Fn() -> bool) {
        let deadline = Instant::now() + TEST_TIMEOUT;
        while !condition() {
            assert!(Instant::now() < deadline, "condition not reached in time");
            sleep(Duration::from_millis(5)).await;
        }
    }

    #[tokio::test]
    async fn spawn_args_cover_contract_flags() {
        let endpoint = r"\\.\pipe\laflix-mpv-test";
        let args = build_spawn_args(endpoint);
        let expected = vec![
            "--idle=yes".to_string(),
            "--no-terminal".to_string(),
            "--force-window=yes".to_string(),
            "--keep-open=no".to_string(),
            format!("--input-ipc-server={endpoint}"),
            "--osd-level=0".to_string(),
            "--osc=no".to_string(),
            "--save-position-on-quit=no".to_string(),
            "--resume-playback=no".to_string(),
            "--load-scripts=no".to_string(),
            "--msg-level=all=warn".to_string(),
            "--user-agent=LAFLIX/0.1".to_string(),
            "--hwdec=auto-safe".to_string(),
            "--cursor-autohide=1000".to_string(),
            "--input-default-bindings=yes".to_string(),
        ];
        assert_eq!(args, expected);
        assert!(!args.iter().any(|arg| arg.contains("--no-config")));
    }

    #[test]
    fn endpoints_are_unique_and_platform_shaped() {
        let first = make_endpoint();
        let second = make_endpoint();
        assert_ne!(first, second);
        #[cfg(windows)]
        {
            assert!(first.starts_with(r"\\.\pipe\laflix-mpv-"));
            assert_eq!(first.len(), r"\\.\pipe\laflix-mpv-".len() + 32);
        }
        #[cfg(unix)]
        {
            assert!(first.ends_with(".sock"));
            assert!(first.contains("laflix-mpv-"));
            let expected_dir = std::env::temp_dir();
            assert!(Path::new(&first).starts_with(expected_dir));
        }
    }

    #[tokio::test]
    async fn spawn_missing_binary_returns_not_found() {
        let missing = std::env::temp_dir().join(format!(
            "laflix-player-missing-mpv-{}",
            Uuid::new_v4().simple()
        ));
        let err = match MpvEngine::spawn(missing).await {
            Ok(_) => panic!("spawn must fail for a missing binary"),
            Err(err) => err,
        };
        assert!(
            matches!(err, LaflixError::NotFound(_)),
            "expected NotFound, got {err:?}"
        );
    }

    #[tokio::test]
    async fn command_round_trips_and_matches_request_id() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();

        let server = tokio::spawn(async move {
            let request = harness.read_request().await;
            let request_id = request["request_id"].as_u64().unwrap();
            assert_eq!(request["command"], json!(["get_property", "pause"]));
            harness.reply_ok(request_id, json!(false)).await;
        });

        let data = engine
            .command(&[json!("get_property"), json!("pause")])
            .await
            .unwrap();
        assert_eq!(data, json!(false));
        assert_eq!(engine.endpoint(), "test-endpoint");
        server.await.unwrap();
    }

    #[tokio::test]
    async fn command_error_reply_maps_to_upstream() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();

        let server = tokio::spawn(async move {
            let request = harness.read_request().await;
            let request_id = request["request_id"].as_u64().unwrap();
            harness.reply_error(request_id, "property not found").await;
        });

        let err = engine
            .command(&[json!("get_property"), json!("nope")])
            .await
            .unwrap_err();
        match err {
            LaflixError::Upstream(message) => {
                assert!(message.contains("property not found"), "message: {message}");
            }
            other => panic!("expected Upstream, got {other:?}"),
        }
        server.await.unwrap();
    }

    #[tokio::test]
    async fn empty_command_is_rejected_without_ipc() {
        let harness = test_harness().await;
        let err = harness.engine.command(&[]).await.unwrap_err();
        assert!(matches!(err, LaflixError::InvalidInput(_)));
        let err = harness.engine.set_property("  ", json!(1)).await.unwrap_err();
        assert!(matches!(err, LaflixError::InvalidInput(_)));
    }

    #[tokio::test]
    async fn set_property_sends_exact_command() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();

        let server = tokio::spawn(async move {
            let request = harness.read_request().await;
            let request_id = request["request_id"].as_u64().unwrap();
            assert_eq!(
                request["command"],
                json!(["set_property", "volume", 42.0])
            );
            harness.reply_ok(request_id, Value::Null).await;
        });

        engine.set_property("volume", json!(42.0)).await.unwrap();
        server.await.unwrap();
    }

    #[tokio::test]
    async fn property_changes_and_events_update_snapshot() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();
        let mut events = engine.subscribe();

        let sample_tracks = json!([
            {"id": 1, "type": "video", "title": "V", "selected": true, "default": true},
            {"id": 2, "type": "audio", "lang": "eng", "codec": "aac", "selected": true, "default": true},
            {"id": 3, "type": "sub", "lang": "eng", "codec": "subrip", "selected": false, "external": true}
        ]);

        harness
            .write_json(&json!({
                "event": "property-change",
                "id": 1,
                "name": "time-pos",
                "data": 12.5
            }))
            .await;
        harness
            .write_json(&json!({
                "event": "property-change",
                "id": 8,
                "data": sample_tracks
            }))
            .await;
        // Observe-id fallback when the event omits "name".
        harness
            .write_json(&json!({
                "event": "property-change",
                "id": 9,
                "data": {"id": 2, "type": "audio"}
            }))
            .await;
        harness
            .write_json(&json!({
                "event": "property-change",
                "id": 10,
                "name": "current-tracks/sub",
                "data": {"id": "3", "type": "sub"}
            }))
            .await;
        harness
            .write_json(&json!({"event": "property-change", "id": 3, "name": "pause", "data": true}))
            .await;
        harness.write_json(&json!({"event": "file-loaded"})).await;
        harness
            .write_json(&json!({
                "event": "end-file",
                "reason": "error",
                "file_error": "Failed to recognize file format"
            }))
            .await;

        wait_until(|| engine.snapshot().last_error.is_some()).await;
        let snap = engine.snapshot();
        assert_eq!(snap.position_seconds, 12.5);
        assert!(snap.paused);
        assert_eq!(snap.tracks.len(), 3);
        assert_eq!(snap.tracks[2].id, "3");
        assert_eq!(snap.tracks[0].kind, laflix_core::models::TrackKind::Video);
        assert_eq!(snap.current_audio_id.as_deref(), Some("2"));
        assert_eq!(snap.current_subtitle_id.as_deref(), Some("3"));
        assert_eq!(snap.current_video_id.as_deref(), Some("1"));
        assert!(snap.ended);
        assert_eq!(
            snap.last_error.as_deref(),
            Some("Failed to recognize file format")
        );
        assert!(snap.alive);

        let first = timeout(TEST_TIMEOUT, events.recv()).await.unwrap().unwrap();
        assert_eq!(first, MpvEvent::FileLoaded);
        let second = timeout(TEST_TIMEOUT, events.recv()).await.unwrap().unwrap();
        assert_eq!(
            second,
            MpvEvent::Ended {
                reason: "error".into()
            }
        );
        let third = timeout(TEST_TIMEOUT, events.recv()).await.unwrap().unwrap();
        assert_eq!(
            third,
            MpvEvent::Error("Failed to recognize file format".into())
        );
    }

    #[tokio::test]
    async fn file_loaded_resets_ended_flag() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();
        engine.state.write().ended = true;
        harness.write_json(&json!({"event": "file-loaded"})).await;
        wait_until(|| !engine.snapshot().ended).await;
    }

    #[tokio::test]
    async fn oversized_line_is_dropped_and_marks_engine_dead() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();
        let mut events = engine.subscribe();
        let huge = vec![b'x'; MAX_LINE_BYTES + 16];
        // Ignore write errors: the client side may close as soon as it detects
        // the oversized line.
        let _ = harness.server_write.write_all(&huge).await;
        let _ = harness.server_write.write_all(b"\n").await;
        let event = timeout(TEST_TIMEOUT, events.recv()).await.unwrap().unwrap();
        assert_eq!(event, MpvEvent::Exited);
        wait_until(|| !engine.is_alive()).await;
        assert!(!engine.snapshot().alive);
    }

    #[tokio::test]
    async fn exit_fails_pending_requests_and_broadcasts_exited() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();
        let mut events = engine.subscribe();

        let server = tokio::spawn(async move {
            let request = harness.read_request().await;
            assert_eq!(request["command"], json!(["get_property", "time-pos"]));
            // Close the connection without replying.
            drop(harness.server_write);
            drop(harness.server_read);
        });

        let err = engine
            .command(&[json!("get_property"), json!("time-pos")])
            .await
            .unwrap_err();
        assert!(
            matches!(err, LaflixError::Upstream(_)),
            "pending request must fail with Upstream, got {err:?}"
        );
        server.await.unwrap();

        let event = timeout(TEST_TIMEOUT, events.recv()).await.unwrap().unwrap();
        assert_eq!(event, MpvEvent::Exited);
        wait_until(|| !engine.is_alive()).await;
        assert!(!engine.snapshot().alive);
        let err = engine.command(&[json!("get_version")]).await.unwrap_err();
        assert!(matches!(err, LaflixError::Unavailable(_)));
    }

    #[tokio::test]
    async fn shutdown_sends_quit_and_is_idempotent() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();
        let mut events = engine.subscribe();

        let server = tokio::spawn(async move {
            let request = harness.read_request().await;
            assert_eq!(request["command"], json!(["quit"]));
            let request_id = request["request_id"].as_u64().unwrap();
            harness.reply_ok(request_id, Value::Null).await;
            drop(harness.server_write);
            drop(harness.server_read);
        });

        timeout(TEST_TIMEOUT, engine.shutdown()).await.unwrap();
        server.await.unwrap();
        assert!(!engine.is_alive());
        let event = timeout(TEST_TIMEOUT, events.recv()).await.unwrap().unwrap();
        assert_eq!(event, MpvEvent::Exited);

        // Second call returns immediately and does not emit another Exited.
        timeout(TEST_TIMEOUT, engine.shutdown()).await.unwrap();
        assert!(timeout(Duration::from_millis(50), events.recv()).await.is_err());
    }

    #[tokio::test]
    async fn load_sends_command_sequence_with_full_options() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();

        let server = tokio::spawn(async move {
            let mut commands = Vec::new();
            // loadfile + 5 property sets + 1 sub-add
            for _ in 0..7 {
                let request = harness.read_request().await;
                let request_id = request["request_id"].as_u64().unwrap();
                commands.push(request["command"].clone());
                harness.reply_ok(request_id, Value::Null).await;
            }
            commands
        });

        let opts = MpvLoadOptions {
            start_seconds: Some(12.5),
            http_headers: vec![
                ("Authorization".into(), "Bearer token".into()),
                ("X-Test".into(), "yes".into()),
            ],
            subtitle_files: vec![(
                PathBuf::from("/tmp/movie.eng.srt"),
                "eng".into(),
                "English".into(),
            )],
            subtitle_scale: Some(150),
            audio_language: Some("jpn".into()),
            subtitle_language: Some("eng".into()),
        };
        engine
            .load("https://cdn.example.com/movie.mkv", opts)
            .await
            .unwrap();

        let commands = server.await.unwrap();
        assert_eq!(
            commands,
            vec![
                json!(["loadfile", "https://cdn.example.com/movie.mkv", "replace", -1, "start=12.5,pause=no"]),
                json!(["set_property", "sub-scale", 1.5]),
                json!(["set_property", "http-header-fields", ["Authorization: Bearer token", "X-Test: yes"]]),
                json!(["set_property", "alang", "jpn"]),
                json!(["set_property", "slang", "eng"]),
                json!(["set_property", "sid", "auto"]),
                json!(["sub-add", "/tmp/movie.eng.srt", "auto", "English", "eng"]),
            ]
        );

        let snap = engine.snapshot();
        assert!(!snap.idle);
        assert!(!snap.paused);
        assert!(!snap.ended);
        assert_eq!(snap.last_error, None);
        assert_eq!(snap.position_seconds, 12.5);
        assert_eq!(snap.volume, 100.0);
        assert_eq!(snap.speed, 1.0);
        assert!(snap.tracks.is_empty());
    }

    #[tokio::test]
    async fn load_minimal_options_disables_subtitles_and_clears_headers() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();

        let server = tokio::spawn(async move {
            let mut commands = Vec::new();
            for _ in 0..6 {
                let request = harness.read_request().await;
                let request_id = request["request_id"].as_u64().unwrap();
                commands.push(request["command"].clone());
                harness.reply_ok(request_id, Value::Null).await;
            }
            commands
        });

        engine
            .load("https://cdn.example.com/movie.mkv", MpvLoadOptions::default())
            .await
            .unwrap();
        let commands = server.await.unwrap();
        assert_eq!(
            commands,
            vec![
                json!(["loadfile", "https://cdn.example.com/movie.mkv", "replace", -1, "pause=no"]),
                json!(["set_property", "sub-scale", 1.0]),
                json!(["set_property", "http-header-fields", []]),
                json!(["set_property", "alang", ""]),
                json!(["set_property", "slang", ""]),
                json!(["set_property", "sid", "no"]),
            ]
        );
    }

    #[tokio::test]
    async fn load_survives_rejected_external_subtitle() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();

        let server = tokio::spawn(async move {
            for index in 0..7 {
                let request = harness.read_request().await;
                let request_id = request["request_id"].as_u64().unwrap();
                if index == 6 {
                    harness.reply_error(request_id, "Failed to open sub file").await;
                } else {
                    harness.reply_ok(request_id, Value::Null).await;
                }
            }
        });

        let opts = MpvLoadOptions {
            subtitle_files: vec![(
                PathBuf::from("/missing/sub.srt"),
                "eng".into(),
                "Missing".into(),
            )],
            ..Default::default()
        };
        engine
            .load("https://cdn.example.com/movie.mkv", opts)
            .await
            .unwrap();
        server.await.unwrap();
        assert_eq!(engine.snapshot().last_error, None);
    }

    #[tokio::test]
    async fn load_rejected_by_mpv_returns_upstream_and_records_error() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();

        let server = tokio::spawn(async move {
            let request = harness.read_request().await;
            let request_id = request["request_id"].as_u64().unwrap();
            harness.reply_error(request_id, "invalid parameter").await;
        });

        let err = engine
            .load("https://cdn.example.com/movie.mkv", MpvLoadOptions::default())
            .await
            .unwrap_err();
        assert!(matches!(err, LaflixError::Upstream(_)));
        server.await.unwrap();
        let snap = engine.snapshot();
        assert!(snap.last_error.is_some());
        assert_eq!(snap.position_seconds, 0.0);
    }

    #[tokio::test]
    async fn load_validates_url_and_subtitle_paths() {
        let harness = test_harness().await;
        let engine = &harness.engine;
        for bad in ["", "   ", "https://example.com/a\nb"] {
            let err = engine
                .load(bad, MpvLoadOptions::default())
                .await
                .unwrap_err();
            assert!(matches!(err, LaflixError::InvalidInput(_)), "url: {bad:?}");
        }
        let opts = MpvLoadOptions {
            subtitle_files: vec![(PathBuf::new(), "eng".into(), "".into())],
            ..Default::default()
        };
        let err = engine
            .load("https://example.com/a.mkv", opts)
            .await
            .unwrap_err();
        assert!(matches!(err, LaflixError::InvalidInput(_)));
    }

    #[tokio::test]
    async fn load_resets_stale_per_file_state() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();
        {
            let mut state = engine.state.write();
            state.tracks = vec![MediaTrack {
                id: "1".into(),
                kind: laflix_core::models::TrackKind::Video,
                title: None,
                lang: None,
                codec: None,
                selected: true,
                external: false,
                default: false,
            }];
            state.current_audio_id = Some("1".into());
            state.video_width = Some(1920);
            state.dropped_frames = Some(9);
            state.cache_seconds = Some(4.0);
            state.paused = true;
            state.ended = true;
            state.last_error = Some("old error".into());
            state.stats.video_codec = Some("h264".into());
            state.volume = 33.0;
            state.speed = 1.5;
        }

        let server = tokio::spawn(async move {
            for _ in 0..6 {
                let request = harness.read_request().await;
                let request_id = request["request_id"].as_u64().unwrap();
                harness.reply_ok(request_id, Value::Null).await;
            }
        });

        let opts = MpvLoadOptions {
            start_seconds: Some(45.0),
            ..Default::default()
        };
        engine
            .load("https://cdn.example.com/episode.mkv", opts)
            .await
            .unwrap();
        server.await.unwrap();

        let snap = engine.snapshot();
        assert_eq!(snap.position_seconds, 45.0);
        assert_eq!(snap.duration_seconds, 0.0);
        assert!(!snap.paused);
        assert!(!snap.ended);
        assert_eq!(snap.last_error, None);
        assert!(snap.tracks.is_empty());
        assert_eq!(snap.current_audio_id, None);
        assert_eq!(snap.video_width, None);
        assert_eq!(snap.dropped_frames, None);
        assert_eq!(snap.cache_seconds, None);
        assert_eq!(snap.stats.video_codec, None);
        // Global mpv settings survive a load.
        assert_eq!(snap.volume, 33.0);
        assert_eq!(snap.speed, 1.5);
    }

    #[tokio::test]
    async fn refresh_stats_reads_demuxer_cache_state() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();

        let server = tokio::spawn(async move {
            let request = harness.read_request().await;
            let request_id = request["request_id"].as_u64().unwrap();
            assert_eq!(
                request["command"],
                json!(["get_property", "demuxer-cache-state"])
            );
            harness
                .reply_ok(
                    request_id,
                    json!({"fw-bytes": 4194304, "cache-duration": 6.5, "eof": false}),
                )
                .await;
        });

        engine.refresh_stats().await.unwrap();
        server.await.unwrap();
        let snap = engine.snapshot();
        assert_eq!(snap.stats.demuxer_cache_bytes, Some(4_194_304));
        assert_eq!(snap.stats.cache_seconds, Some(6.5));
        assert_eq!(snap.cache_seconds, Some(6.5));
    }

    #[tokio::test]
    async fn subscribe_capacity_delivers_events_in_order() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();
        let mut events = engine.subscribe();
        for _ in 0..3 {
            harness.write_json(&json!({"event": "file-loaded"})).await;
        }
        for _ in 0..3 {
            let event = timeout(TEST_TIMEOUT, events.recv()).await.unwrap().unwrap();
            assert_eq!(event, MpvEvent::FileLoaded);
        }
    }

    #[tokio::test]
    async fn request_times_out_and_cleans_pending_entry() {
        let mut harness = test_harness().await;
        let engine = harness.engine.clone();

        // Send a command with a tiny timeout through send_request directly;
        // the server reads it but never replies.
        let (read_done_tx, read_done_rx) = oneshot::channel();
        let server = tokio::spawn(async move {
            let request = harness.read_request().await;
            assert_eq!(request["command"], json!(["screenshot"]));
            let _ = read_done_tx.send(());
            // Hold the connection open until the client drops.
            sleep(Duration::from_millis(300)).await;
        });

        let err = engine
            .send_request(&[json!("screenshot")], Duration::from_millis(60))
            .await
            .unwrap_err();
        assert!(matches!(err, CmdError::Timeout(_)));
        timeout(TEST_TIMEOUT, read_done_rx).await.unwrap().unwrap();
        assert!(
            engine.pending.lock().is_empty(),
            "timed-out request must be removed from pending"
        );
        server.await.unwrap();
    }
}
