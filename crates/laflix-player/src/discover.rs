//! mpv binary discovery and version probing.
//!
//! Discovery order is: `LAFLIX_MPV_PATH` override, `PATH`, then the platform
//! common install directories supplied by [`discover_mpv`]. Only real files
//! with the executable name (`mpv.exe` on Windows, `mpv` elsewhere) are
//! accepted — libmpv DLLs/shared objects are never picked up.

use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Executable name searched for on the current platform.
#[cfg(windows)]
pub const MPV_EXE_NAME: &str = "mpv.exe";
/// Executable name searched for on the current platform.
#[cfg(not(windows))]
pub const MPV_EXE_NAME: &str = "mpv";

/// Version probe timeout: `mpv --version` prints a few lines and exits.
const VERSION_TIMEOUT: Duration = Duration::from_secs(3);
const VERSION_POLL_INTERVAL: Duration = Duration::from_millis(25);
const VERSION_OUTPUT_CAP: u64 = 8192;

/// Locate a usable mpv binary using the real process environment and platform
/// common install locations.
pub fn discover_mpv() -> Option<PathBuf> {
    let env_override = std::env::var("LAFLIX_MPV_PATH").ok();
    let path_var = std::env::var("PATH").ok();
    let extra_dirs = platform_common_dirs();
    discover_mpv_in(env_override.as_deref(), path_var.as_deref(), &extra_dirs)
}

/// Testable discovery core.
///
/// 1. `env_override` — accepted when it names an existing executable file.
/// 2. `path_var` — split with the platform path separator; each directory is
///    checked for the mpv executable.
/// 3. `extra_dirs` — additional directories checked in order in the same way.
pub fn discover_mpv_in(
    env_override: Option<&str>,
    path_var: Option<&str>,
    extra_dirs: &[PathBuf],
) -> Option<PathBuf> {
    if let Some(raw) = env_override {
        let cleaned = raw.trim().trim_matches('"');
        if !cleaned.is_empty() {
            let candidate = PathBuf::from(cleaned);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }

    if let Some(paths) = path_var {
        for entry in std::env::split_paths(OsStr::new(paths)) {
            let text = entry.to_string_lossy();
            let cleaned = text.trim().trim_matches('"');
            if cleaned.is_empty() {
                continue;
            }
            if let Some(found) = dir_candidate(Path::new(cleaned)) {
                return Some(found);
            }
        }
    }

    for dir in extra_dirs {
        if let Some(found) = dir_candidate(dir) {
            return Some(found);
        }
    }

    None
}

/// Run `<binary> --version` with a hard 3 s timeout and return the version
/// line trimmed to `mpv <version>` (e.g. `"mpv 0.38.0"`). Returns `None` if the
/// binary cannot be spawned, times out, exits non-zero, or prints no mpv line.
pub fn mpv_version(binary: &Path) -> Option<String> {
    let mut command = Command::new(binary);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hide_console(&mut command);
    let mut child = command.spawn().ok()?;

    let deadline = Instant::now() + VERSION_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(VERSION_POLL_INTERVAL);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    if !status.success() {
        return None;
    }

    let mut raw = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let mut limited = stdout.take(VERSION_OUTPUT_CAP);
        if limited.read_to_end(&mut raw).is_err() {
            return None;
        }
    }
    let output = String::from_utf8_lossy(&raw);
    parse_version_output(&output)
}

fn dir_candidate(dir: &Path) -> Option<PathBuf> {
    let candidate = dir.join(MPV_EXE_NAME);
    if is_executable_file(&candidate) {
        Some(candidate)
    } else {
        None
    }
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    true
}

#[cfg(windows)]
fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW: never flash a console for the `--version` probe.
    command.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn hide_console(_command: &mut Command) {}

#[cfg(windows)]
fn platform_common_dirs() -> Vec<PathBuf> {
    fn env_dir(name: &str, fallback: Option<&str>) -> Option<PathBuf> {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| fallback.map(PathBuf::from))
    }

    let mut dirs = Vec::new();
    if let Some(program_files) = env_dir("ProgramFiles", Some(r"C:\Program Files")) {
        dirs.push(program_files.join("mpv"));
    }
    if let Some(local_app_data) = env_dir("LOCALAPPDATA", None) {
        dirs.push(local_app_data.join("Programs").join("mpv"));
        dirs.push(local_app_data.join("Microsoft").join("WinGet").join("Links"));
    }
    if let Some(program_data) = env_dir("ProgramData", Some(r"C:\ProgramData")) {
        dirs.push(program_data.join("chocolatey").join("bin"));
    }
    if let Some(user_profile) = env_dir("USERPROFILE", None) {
        dirs.push(user_profile.join("scoop").join("shims"));
    }
    dirs.push(PathBuf::from(r"C:\tools\mpv"));
    dirs
}

#[cfg(target_os = "macos")]
fn platform_common_dirs() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/Applications/mpv.app/Contents/MacOS"),
    ]
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_common_dirs() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/usr/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/snap/bin"),
        PathBuf::from("/var/lib/flatpak/exports/bin"),
    ]
}

#[cfg(not(any(windows, unix)))]
fn platform_common_dirs() -> Vec<PathBuf> {
    Vec::new()
}

/// Extract `mpv <version>` from `mpv --version` output. The first non-empty
/// line mentioning mpv is used; its first two whitespace-separated tokens are
/// returned when the first token is the binary name.
fn parse_version_output(output: &str) -> Option<String> {
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if !line.to_ascii_lowercase().contains("mpv") {
            continue;
        }
        let mut tokens = line.split_whitespace();
        let Some(first) = tokens.next() else {
            continue;
        };
        if first.eq_ignore_ascii_case("mpv") || first.to_ascii_lowercase().starts_with("mpv") {
            return match tokens.next() {
                Some(version) => Some(format!("{first} {version}")),
                None => Some(first.to_string()),
            };
        }
        return Some(line.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("laflix-player-test-{}", Uuid::new_v4()));
            std::fs::create_dir_all(&path).expect("create temp test dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn write_fake_mpv(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, b"fake mpv binary").expect("write fake mpv");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&path).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&path, perms).unwrap();
        }
        path
    }

    #[test]
    fn override_is_used_when_it_is_an_existing_file() {
        let temp = TempDir::new();
        let override_path = write_fake_mpv(temp.path(), "custom-mpv");
        let path_dir = temp.path().join("bin");
        std::fs::create_dir_all(&path_dir).unwrap();
        write_fake_mpv(&path_dir, MPV_EXE_NAME);

        let override_text = override_path.to_string_lossy().into_owned();
        let path_var = std::env::join_paths([&path_dir]).unwrap();
        let found = discover_mpv_in(
            Some(&override_text),
            path_var.to_str(),
            &[],
        );
        assert_eq!(found, Some(override_path));
    }

    #[test]
    fn override_with_quotes_and_whitespace_is_trimmed() {
        let temp = TempDir::new();
        let override_path = write_fake_mpv(temp.path(), "custom-mpv");
        let quoted = format!("  \"{}\"  ", override_path.display());
        let found = discover_mpv_in(Some(&quoted), None, &[]);
        assert_eq!(found, Some(override_path));
    }

    #[test]
    fn missing_override_falls_through_to_path() {
        let temp = TempDir::new();
        let missing = temp.path().join("does-not-exist").join("mpv");
        let path_dir = temp.path().join("bin");
        std::fs::create_dir_all(&path_dir).unwrap();
        let expected = write_fake_mpv(&path_dir, MPV_EXE_NAME);

        let missing_text = missing.to_string_lossy().into_owned();
        let path_var = std::env::join_paths([&path_dir]).unwrap();
        let found = discover_mpv_in(Some(&missing_text), path_var.to_str(), &[]);
        assert_eq!(found, Some(expected));
    }

    #[test]
    fn override_pointing_to_directory_is_rejected() {
        let temp = TempDir::new();
        let path_dir = temp.path().join("bin");
        std::fs::create_dir_all(&path_dir).unwrap();
        let expected = write_fake_mpv(&path_dir, MPV_EXE_NAME);

        let dir_text = path_dir.to_string_lossy().into_owned();
        let path_var = std::env::join_paths([&path_dir]).unwrap();
        let found = discover_mpv_in(Some(&dir_text), path_var.to_str(), &[]);
        // Directory override is skipped; PATH resolves the executable inside it.
        assert_eq!(found, Some(expected));
    }

    #[test]
    fn path_entries_skip_missing_dirs_and_libmpv_names() {
        let temp = TempDir::new();
        let missing_dir = temp.path().join("missing");
        let dll_dir = temp.path().join("dll");
        std::fs::create_dir_all(&dll_dir).unwrap();
        // libmpv is not an executable match and must never be picked up.
        std::fs::write(dll_dir.join("libmpv-2.dll"), b"dll").unwrap();
        std::fs::write(dll_dir.join("mpv-2.dll"), b"dll").unwrap();

        let real_dir = temp.path().join("real");
        std::fs::create_dir_all(&real_dir).unwrap();
        let expected = write_fake_mpv(&real_dir, MPV_EXE_NAME);

        let path_var = std::env::join_paths([&missing_dir, &dll_dir, &real_dir]).unwrap();
        let found = discover_mpv_in(None, path_var.to_str(), &[]);
        assert_eq!(found, Some(expected));
    }

    #[test]
    fn empty_path_entries_are_skipped() {
        let temp = TempDir::new();
        let real_dir = temp.path().join("real");
        std::fs::create_dir_all(&real_dir).unwrap();
        let expected = write_fake_mpv(&real_dir, MPV_EXE_NAME);

        let sep = if cfg!(windows) { ";" } else { ":" };
        let real_text = real_dir.to_string_lossy().into_owned();
        let path_var = format!("{sep}{sep}{real_text}{sep}");
        let found = discover_mpv_in(None, Some(&path_var), &[]);
        assert_eq!(found, Some(expected));
    }

    #[test]
    fn extra_dirs_are_checked_after_path() {
        let temp = TempDir::new();
        let empty_path_dir = temp.path().join("empty-bin");
        std::fs::create_dir_all(&empty_path_dir).unwrap();
        let extra_dir = temp.path().join("common");
        std::fs::create_dir_all(&extra_dir).unwrap();
        let expected = write_fake_mpv(&extra_dir, MPV_EXE_NAME);

        let path_var = std::env::join_paths([&empty_path_dir]).unwrap();
        let found = discover_mpv_in(
            None,
            path_var.to_str(),
            &[temp.path().join("nope"), extra_dir],
        );
        assert_eq!(found, Some(expected));
    }

    #[test]
    fn path_wins_over_extra_dirs() {
        let temp = TempDir::new();
        let path_dir = temp.path().join("bin");
        let extra_dir = temp.path().join("common");
        std::fs::create_dir_all(&path_dir).unwrap();
        std::fs::create_dir_all(&extra_dir).unwrap();
        let from_path = write_fake_mpv(&path_dir, MPV_EXE_NAME);
        write_fake_mpv(&extra_dir, MPV_EXE_NAME);

        let path_var = std::env::join_paths([&path_dir]).unwrap();
        let found = discover_mpv_in(None, path_var.to_str(), &[extra_dir]);
        assert_eq!(found, Some(from_path));
    }

    #[test]
    fn nothing_found_returns_none() {
        let temp = TempDir::new();
        let empty_dir = temp.path().join("empty");
        std::fs::create_dir_all(&empty_dir).unwrap();
        let path_var = std::env::join_paths([&empty_dir]).unwrap();
        let found = discover_mpv_in(
            Some(""),
            path_var.to_str(),
            &[temp.path().join("also-missing")],
        );
        assert_eq!(found, None);
    }

    #[test]
    fn version_parser_extracts_first_two_tokens() {
        assert_eq!(
            parse_version_output("mpv 0.38.0 Copyright © 2024 mpv contributors\n"),
            Some("mpv 0.38.0".into())
        );
        assert_eq!(
            parse_version_output("mpv 0.37.0\r\nffmpeg version 7.1\r\n"),
            Some("mpv 0.37.0".into())
        );
        assert_eq!(
            parse_version_output("some banner line\nmpv v0.36.0-123-gabcdef\nbuilt on linux\n"),
            Some("mpv v0.36.0-123-gabcdef".into())
        );
        assert_eq!(parse_version_output(""), None);
        assert_eq!(parse_version_output("   \n\n"), None);
        assert_eq!(parse_version_output("ffmpeg version 7.1\nbuilt with clang\n"), None);
        assert_eq!(parse_version_output("mpv\n"), Some("mpv".into()));
    }

    #[test]
    fn version_probe_on_missing_binary_returns_none() {
        let temp = TempDir::new();
        let missing = temp.path().join("not-mpv");
        assert_eq!(mpv_version(&missing), None);
    }
}
