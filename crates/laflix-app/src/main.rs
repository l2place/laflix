#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod theme;
mod ui;

use std::sync::Arc;

use eframe::egui;

fn window_icon() -> Option<Arc<egui::IconData>> {
    let bytes = include_bytes!("../assets/icon.png");
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }))
}

const APP_USER_MODEL_ID: &str = "LAFLIX.Desktop";

#[cfg(windows)]
fn register_app_user_model_id() {
    #[link(name = "shell32")]
    extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
    }
    let wide: Vec<u16> = APP_USER_MODEL_ID
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // Keeps taskbar grouping and Start Menu shortcuts tied to one app identity.
    unsafe {
        SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
    }
}

#[cfg(not(windows))]
fn register_app_user_model_id() {}

/// Dead-centres the real outer window frame (including title bar and borders)
/// in the primary monitor's work area. eframe's `centered` option positions the
/// client area, which leaves the frame visibly low and slightly right.
#[cfg(windows)]
pub(crate) fn center_window_on_primary_monitor(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(
            action: u32,
            param: u32,
            value: *mut core::ffi::c_void,
            win_ini: u32,
        ) -> i32;
        fn GetWindowRect(hwnd: *mut core::ffi::c_void, rect: *mut Rect) -> i32;
        fn SetWindowPos(
            hwnd: *mut core::ffi::c_void,
            insert_after: *mut core::ffi::c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        fn DwmSetWindowAttribute(
            hwnd: *mut core::ffi::c_void,
            attribute: u32,
            value: *const core::ffi::c_void,
            size: u32,
        ) -> i32;
    }

    // DWMWA_BORDER_COLOR with DWMWA_COLOR_NONE removes the DWM frame line on
    // borderless windows (Windows 11+; harmless failure on older builds).
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

    const SPI_GETWORKAREA: u32 = 0x0030;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;

    let Ok(handle) = cc.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd = win32.hwnd.get() as *mut core::ffi::c_void;
    unsafe {
        let mut work = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut work as *mut Rect as *mut core::ffi::c_void,
            0,
        ) == 0
        {
            return;
        }
        let mut window = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut window) == 0 {
            return;
        }
        let width = window.right - window.left;
        let height = window.bottom - window.top;
        let x = work.left + ((work.right - work.left - width) / 2).max(0);
        let y = work.top + ((work.bottom - work.top - height) / 2).max(0);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &DWMWA_COLOR_NONE as *const u32 as *const core::ffi::c_void,
            4,
        );
    }
}

#[cfg(not(windows))]
pub(crate) fn center_window_on_primary_monitor(_cc: &eframe::CreationContext<'_>) {}

#[cfg(windows)]
pub(crate) fn window_hwnd(cc: &eframe::CreationContext<'_>) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle() {
        Ok(handle) => match handle.as_raw() {
            RawWindowHandle::Win32(win32) => win32.hwnd.get(),
            _ => 0,
        },
        Err(_) => 0,
    }
}

#[cfg(not(windows))]
pub(crate) fn window_hwnd(_cc: &eframe::CreationContext<'_>) -> isize {
    0
}

fn main() -> eframe::Result {
    register_app_user_model_id();
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,laflix_app=debug")),
        )
        .try_init();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("LAFLIX")
        .with_app_id(APP_USER_MODEL_ID)
        .with_decorations(false)
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([1060.0, 680.0]);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        // Opens centred on the primary monitor on every launch.
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "LAFLIX",
        options,
        Box::new(|cc| Ok(Box::new(app::LaflixApp::new(cc)))),
    )
}
