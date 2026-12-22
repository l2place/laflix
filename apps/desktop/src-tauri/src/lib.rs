//! LAFLIX desktop shell (Tauri 2).
//!
//! The Rust core runs in-process: the local Axum API is bound to an ephemeral
//! loopback port with a per-run bearer token, and the webview fetches that
//! bootstrap object through the `api_bootstrap` command. Add-ons, torrents and
//! playback all live in the same Rust process; nothing listens on a public
//! interface.

use std::net::TcpListener as StdTcpListener;
use std::sync::mpsc;
use std::time::Duration;

use laflix_api::AppState;
use laflix_core::AppPaths;
use laflix_security::generate_token;
use serde::Serialize;
use tauri::{Manager, RunEvent};
use tracing_subscriber::EnvFilter;

/// Bootstrap data handed to the frontend: where the local API listens and the
/// bearer token for this run.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapInfo {
    pub base_url: String,
    pub token: String,
}

#[tauri::command]
fn api_bootstrap(state: tauri::State<'_, BootstrapInfo>) -> BootstrapInfo {
    state.inner().clone()
}

#[tauri::command]
fn app_version() -> &'static str {
    laflix_api::VERSION
}

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,laflix_api=info")))
        .with_target(false)
        .compact()
        .try_init();

    let paths = AppPaths::resolve();
    if let Err(err) = paths.ensure() {
        eprintln!("LAFLIX: cannot create app directories: {err}");
        std::process::exit(1);
    }

    // Bind synchronously so the port is known before the webview loads, then
    // hand the non-blocking std listener to the async runtime thread.
    let std_listener = match StdTcpListener::bind(("127.0.0.1", 0)) {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("LAFLIX: cannot bind the local API port: {err}");
            std::process::exit(1);
        }
    };
    if let Err(err) = std_listener.set_nonblocking(true) {
        eprintln!("LAFLIX: cannot configure the local API listener: {err}");
        std::process::exit(1);
    }
    let port = match std_listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(err) => {
            eprintln!("LAFLIX: cannot read the local API port: {err}");
            std::process::exit(1);
        }
    };
    let token = generate_token();
    let bootstrap = BootstrapInfo {
        base_url: format!("http://127.0.0.1:{port}"),
        token: token.clone(),
    };

    let (ready_tx, ready_rx) = mpsc::channel::<Result<AppState, String>>();
    let init_paths = paths.clone();
    let init_token = token.clone();
    std::thread::Builder::new()
        .name("laflix-core".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(err) => {
                    let _ = ready_tx.send(Err(format!("cannot start async runtime: {err}")));
                    return;
                }
            };
            let result = runtime.block_on(async move {
                let state = AppState::initialize(init_paths, init_token)
                    .await
                    .map_err(|e| e.to_string())?;
                let listener = tokio::net::TcpListener::from_std(std_listener)
                    .map_err(|e| format!("cannot adopt API listener: {e}"))?;
                let serve_state = state.clone();
                tokio::spawn(async move {
                    if let Err(err) = laflix_api::serve(serve_state, listener, std::future::pending::<()>()).await {
                        tracing::error!(%err, "local API server stopped");
                    }
                });
                Ok::<AppState, String>(state)
            });
            let ok = result.is_ok();
            let _ = ready_tx.send(result);
            if !ok {
                return;
            }
            // Keep the runtime (and therefore the spawned server + health-check
            // tasks) alive for the lifetime of the process.
            std::mem::forget(runtime);
            loop {
                std::thread::park();
            }
        })
        .expect("spawn laflix-core thread");

    let managed_state: std::sync::Mutex<Option<AppState>> = std::sync::Mutex::new(None);
    let app = tauri::Builder::default()
        .manage(bootstrap)
        .manage(managed_state)
        .invoke_handler(tauri::generate_handler![api_bootstrap, app_version])
        .setup(move |app| {
            match ready_rx.recv_timeout(Duration::from_secs(45)) {
                Ok(Ok(state)) => {
                    tracing::info!(
                        port,
                        mpv = state.player.engine_available(),
                        torrent = state.torrent.is_some(),
                        "LAFLIX desktop core ready"
                    );
                    if let Ok(mut slot) = app.state::<std::sync::Mutex<Option<AppState>>>().lock() {
                        *slot = Some(state);
                    }
                }
                Ok(Err(err)) => {
                    eprintln!("LAFLIX: core failed to start: {err}");
                    let handle = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = handle.exit(1);
                    });
                }
                Err(err) => {
                    eprintln!("LAFLIX: core did not become ready in time: {err}");
                    let handle = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = handle.exit(1);
                    });
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building LAFLIX");

    app.run(move |app_handle, event| {
        if let RunEvent::Exit = event {
            if let Ok(mut slot) = app_handle.state::<std::sync::Mutex<Option<AppState>>>().lock() {
                if let Some(state) = slot.take() {
                    let _ = tauri::async_runtime::block_on(async move {
                        let _ = tokio::time::timeout(Duration::from_secs(4), state.webplayer.shutdown()).await;
                        let _ = tokio::time::timeout(Duration::from_secs(4), state.player.shutdown()).await;
                        if let Some(torrent) = &state.torrent {
                            let _ = tokio::time::timeout(Duration::from_secs(4), torrent.stop_all(true)).await;
                        }
                    });
                }
            }
        }
    });
}
