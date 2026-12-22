//! Standalone LAFLIX backend entry point.
//!
//! Runs the local API server without the Tauri shell: `npm run dev` (Vite) reads
//! the port/token files this binary writes into the data directory to reach it.
//! Also useful for headless/CI testing of the Rust core.

use std::io::Write;
use std::time::Duration;

use laflix_api::{bind, serve, AppState};
use laflix_core::AppPaths;
use laflix_security::generate_token;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,laflix_api=debug")),
        )
        .with_target(false)
        .compact()
        .init();

    let paths = AppPaths::resolve();
    if let Err(err) = paths.ensure() {
        eprintln!("LAFLIX: cannot create data directories: {err}");
        std::process::exit(1);
    }

    let token = generate_token();
    let state = match AppState::initialize(paths.clone(), token.clone()).await {
        Ok(state) => state,
        Err(err) => {
            eprintln!("LAFLIX: failed to initialize backend: {err}");
            std::process::exit(1);
        }
    };

    let port: u16 = std::env::var("LAFLIX_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let (listener, actual_port) = match bind(port).await {
        Ok(v) => v,
        Err(err) => {
            eprintln!("LAFLIX: {err}");
            std::process::exit(1);
        }
    };

    // Write discovery files for the Vite dev middleware. They live in the data
    // directory, which is user-scoped; on Unix we tighten file permissions.
    let port_path = paths.data_dir.join("dev-port");
    let token_path = paths.data_dir.join("dev-token");
    if let Err(err) = write_private(&port_path, &actual_port.to_string()) {
        eprintln!("LAFLIX: warning: could not write {}: {err}", port_path.display());
    }
    if let Err(err) = write_private(&token_path, &token) {
        eprintln!("LAFLIX: warning: could not write {}: {err}", token_path.display());
    }

    tracing::info!(
        port = actual_port,
        data_dir = %paths.data_dir.display(),
        db = %paths.db_path.display(),
        mpv = state.player.engine_available(),
        torrent = state.torrent.is_some(),
        "LAFLIX backend listening on http://127.0.0.1:{actual_port}"
    );
    println!("LAFLIX backend ready: http://127.0.0.1:{actual_port} (token in dev-token)");

    let shutdown = async {
        let ctrl_c = async {
            let _ = tokio::signal::ctrl_c().await;
        };
        #[cfg(unix)]
        let terminate = async {
            if let Ok(mut sig) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                sig.recv().await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        #[cfg(not(unix))]
        let terminate = std::future::pending::<()>();
        tokio::select! {
            _ = ctrl_c => {},
            _ = terminate => {},
        }
        tracing::info!("shutdown signal received; stopping player and torrent session");
    };

    if let Err(err) = serve(state.clone(), listener, shutdown).await {
        eprintln!("LAFLIX: server error: {err}");
    }
    // Best-effort teardown after the HTTP server has stopped.
    let _ = tokio::time::timeout(Duration::from_secs(5), state.webplayer.shutdown()).await;
    let _ = tokio::time::timeout(Duration::from_secs(5), state.player.shutdown()).await;
    if let Some(torrent) = &state.torrent {
        let _ = tokio::time::timeout(Duration::from_secs(5), torrent.stop_all(true)).await;
    }
    let _ = std::fs::remove_file(&port_path);
    let _ = std::fs::remove_file(&token_path);
}

fn write_private(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(contents.as_bytes())?;
    file.write_all(b"\n")?;
    file.flush()
}
