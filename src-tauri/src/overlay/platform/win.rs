//! Windows backend: reads back WS_EX_NOACTIVATE / WS_EX_TRANSPARENT / WS_EX_TOPMOST,
//! display affinity and per-monitor-v2 DPI awareness, and re-raises the overlay above
//! other always-on-top windows. It never sends input.
//!
//! Tauri (tao) sets the flags itself from `focusable(false)` and
//! `set_ignore_cursor_events(true)`, and rewrites the extended style whenever its own
//! state changes, so we do not set them by hand; we check them.

use super::{OverlayPlatform, WindowFlags};
use windows_sys::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, DPI_AWARENESS_CONTEXT_SYSTEM_AWARE,
    DPI_AWARENESS_CONTEXT_UNAWARE, DPI_AWARENESS_CONTEXT_UNAWARE_GDISCALED,
    GetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowDisplayAffinity, GetWindowLongPtrW, HWND_TOPMOST, IsIconic, IsWindow,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SetForegroundWindow, SetWindowPos,
    WDA_EXCLUDEFROMCAPTURE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

pub struct Backend;

impl OverlayPlatform for Backend {
    fn platform(&self) -> &'static str {
        "windows"
    }

    fn window_flags(&self, window: &tauri::WebviewWindow) -> Option<WindowFlags> {
        let hwnd = window.hwnd().ok()?.0 as windows_sys::Win32::Foundation::HWND;
        // SAFETY: `hwnd` is a live window owned by this process; both calls only read.
        let (style, affinity) = unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let mut affinity = 0u32;
            GetWindowDisplayAffinity(hwnd, &mut affinity);
            (style, affinity)
        };
        let has = |flag: u32| style & flag == flag;
        Some(WindowFlags {
            no_activate: has(WS_EX_NOACTIVATE),
            click_through: has(WS_EX_TRANSPARENT | WS_EX_LAYERED),
            topmost: has(WS_EX_TOPMOST),
            hidden_from_capture: affinity == WDA_EXCLUDEFROMCAPTURE,
        })
    }

    fn activate_window(&self, handle: u64) -> bool {
        let hwnd = handle as usize as windows_sys::Win32::Foundation::HWND;
        // SAFETY: `IsWindow` checks the handle first; the others only change which
        // window is active. No input is sent.
        unsafe { IsWindow(hwnd) != 0 && IsIconic(hwnd) == 0 && SetForegroundWindow(hwnd) != 0 }
    }

    fn raise_window(&self, window: &tauri::WebviewWindow) -> bool {
        let Ok(hwnd) = window.hwnd() else {
            return false;
        };
        let hwnd = hwnd.0 as windows_sys::Win32::Foundation::HWND;
        // SAFETY: `hwnd` is a live window owned by this process. Only its z-order changes:
        // no move, no resize, no activation.
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            ) != 0
        }
    }

    fn dpi_awareness(&self) -> &'static str {
        // SAFETY: plain reads of this thread's DPI context; no pointers are dereferenced.
        unsafe {
            let ctx = GetThreadDpiAwarenessContext();
            let known = [
                (DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, "per-monitor-v2"),
                (DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE, "per-monitor"),
                (DPI_AWARENESS_CONTEXT_SYSTEM_AWARE, "system"),
                (
                    DPI_AWARENESS_CONTEXT_UNAWARE_GDISCALED,
                    "unaware-gdi-scaled",
                ),
                (DPI_AWARENESS_CONTEXT_UNAWARE, "unaware"),
            ];
            known
                .iter()
                .find(|(k, _)| AreDpiAwarenessContextsEqual(ctx, *k) != 0)
                .map_or("unknown", |(_, name)| *name)
        }
    }
}
