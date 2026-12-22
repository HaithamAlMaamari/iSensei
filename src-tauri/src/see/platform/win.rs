//! Windows backend: UI Automation, PrintWindow capture, Windows.Media.Ocr.
//!
//! Reads only. Nothing here sends input to any window.
//!
//! Logic ported from OpenClicky (`windows/src/OpenClicky.Windows/Platform/`:
//! `UiaSupport.cs`, `ScreenTextRecognizer.cs`, `ScreenCapture.cs`,
//! `NativeMethods.IsProcessElevated`, `VisibleFrame`, `IsCloaked`),
//! Copyright (c) 2026 Prasanth Sasikumar and OpenClicky contributors, MIT.
//! Rewritten in Rust; changes: one window via PrintWindow instead of whole
//! screens, a capped breadth-first walk with a time budget, password values
//! never requested, and both English and Arabic OCR engines.

use std::cell::Cell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, HANDLE, HWND, LPARAM, POINT, RECT,
};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ, ReleaseDC,
    SRCCOPY, SelectObject,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GA_ROOT, GW_HWNDNEXT, GW_HWNDPREV, GW_OWNER, GWL_EXSTYLE, GWL_STYLE,
    GetAncestor, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, WS_CAPTION,
    WS_EX_LAYOUTRTL, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WindowFromPoint,
};
use windows::core::{BOOL, BSTR, HSTRING, Interface, PWSTR};

use super::{Captured, PointedElement, SeeError, Target, WalkLimits, WindowReader};
use crate::see::ocr::RawLine;
use crate::see::popups::Popup;
use crate::see::types::{Image, OcrWord, Rect, UiNode, WindowInfo};

/// PW_RENDERFULLCONTENT: lets PrintWindow capture GPU-drawn (DirectComposition) windows.
const PW_RENDERFULLCONTENT: u32 = 0x2;

/// Shell windows that are never "the app in front".
const SHELL_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "Windows.UI.Core.CoreWindow",
];

pub struct Backend;

fn os(context: &str, e: windows::core::Error) -> SeeError {
    SeeError::Os(format!("{context}: {:#010x}", e.code().0))
}

thread_local! {
    static THREAD_READY: Cell<bool> = const { Cell::new(false) };
}

/// COM (multithreaded, also starts WinRT) and per-monitor-v2 DPI awareness for
/// this thread only, so rectangles are physical pixels even in the debug tool.
fn prepare_thread() {
    THREAD_READY.with(|ready| {
        if ready.get() {
            return;
        }
        unsafe {
            // S_FALSE (already initialised) is fine; a different mode is reported
            // by the calls that need COM.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        ready.set(true);
    });
}

fn hwnd(handle: u64) -> HWND {
    HWND(handle as usize as *mut c_void)
}

fn to_rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

fn wide_to_string(buf: &[u16], len: i32) -> String {
    let n = (len.max(0) as usize).min(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    wide_to_string(&buf, n)
}

fn window_text(h: HWND) -> String {
    let mut buf = vec![0u16; 512];
    let n = unsafe { GetWindowTextW(h, &mut buf) };
    wide_to_string(&buf, n)
}

fn process_id(h: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

fn is_cloaked(h: HWND) -> bool {
    let mut cloaked: u32 = 0;
    unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
    }
}

/// The visible frame (no invisible resize borders), falling back to GetWindowRect.
fn visible_frame(h: HWND) -> Rect {
    let mut r = RECT::default();
    let ok = unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok()
    };
    if ok && r.right > r.left {
        return to_rect(r);
    }
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(h, &mut r) };
    to_rect(r)
}

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

fn process_name(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let h = OwnedHandle(h);
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        if QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
            .is_err()
        {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .to_lowercase()
    }
}

/// `Some(true)` elevated, `Some(false)` not, `Err(true)` token access denied.
fn token_elevated(process: HANDLE) -> Result<bool, bool> {
    unsafe {
        let mut token = HANDLE::default();
        if let Err(e) = OpenProcessToken(process, TOKEN_QUERY, &mut token) {
            return Err(e.code() == ERROR_ACCESS_DENIED.to_hresult());
        }
        let token = OwnedHandle(token);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret = 0u32;
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some(&mut elevation as *mut TOKEN_ELEVATION as *mut c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret,
        )
        .map(|_| elevation.TokenIsElevated != 0)
        .map_err(|_| false)
    }
}

/// Whether the target runs as administrator while we do not (the OS then hides
/// its accessibility tree from us). `None` when it cannot be told.
fn elevated_above_us(pid: u32) -> Option<bool> {
    let we_are = token_elevated(unsafe { GetCurrentProcess() }).ok()?;
    if we_are {
        return Some(false);
    }
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let h = OwnedHandle(h);
    match token_elevated(h.0) {
        Ok(elevated) => Some(elevated),
        // A normal app can read the token of another normal app of the same user;
        // refusal means the target sits above us.
        Err(true) => Some(true),
        Err(false) => None,
    }
}

/// UWP apps (Settings, Calculator) live in an ApplicationFrameHost frame; the real
/// app is the child window from another process.
fn hosted_app_pid(frame: HWND, frame_pid: u32) -> Option<u32> {
    struct Search {
        frame_pid: u32,
        found: u32,
    }
    unsafe extern "system" fn visit(child: HWND, lparam: LPARAM) -> BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let pid = process_id(child);
        if pid != 0 && pid != search.frame_pid {
            search.found = pid;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut search = Search {
        frame_pid,
        found: 0,
    };
    unsafe {
        let _ = EnumChildWindows(
            Some(frame),
            Some(visit),
            LPARAM(&mut search as *mut Search as isize),
        );
    }
    (search.found != 0).then_some(search.found)
}

fn is_app_window(h: HWND, skip_process: u32) -> bool {
    unsafe {
        if h.is_invalid() || !IsWindowVisible(h).as_bool() || is_cloaked(h) {
            return false;
        }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
    }
    let class = class_name(h);
    if SHELL_CLASSES.contains(&class.as_str()) {
        return false;
    }
    process_id(h) != skip_process && !visible_frame(h).is_empty()
}

/// Class of the menus Windows itself draws. They have no owner.
const SYSTEM_MENU: &str = "#32768";

/// Whether `h` is a menu or drop-down open over `main`: a visible window of the same
/// thread, without a caption, owned by `main` directly or through another menu.
fn is_popup_of(h: HWND, main: HWND, thread: u32) -> bool {
    if h == main
        || !unsafe { IsWindowVisible(h) }.as_bool()
        || unsafe { GetWindowThreadProcessId(h, None) } != thread
        || is_cloaked(h)
    {
        return false;
    }
    if class_name(h) == SYSTEM_MENU {
        return true;
    }
    let has_caption =
        |h: HWND| unsafe { GetWindowLongW(h, GWL_STYLE) } as u32 & WS_CAPTION.0 == WS_CAPTION.0;
    // Shadows let the mouse through; tooltips stay on top of everything.
    let ex = unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32;
    if has_caption(h) || ex & (WS_EX_TRANSPARENT.0 | WS_EX_TOPMOST.0) != 0 {
        return false;
    }
    let mut at = h;
    for _ in 0..6 {
        match unsafe { GetWindow(at, GW_OWNER) } {
            Ok(o) if o == main => return true,
            // A dialog's own menu belongs to the dialog, not to the window behind it.
            Ok(o) if !o.is_invalid() && !has_caption(o) => at = o,
            _ => return false,
        }
    }
    false
}

/// Most menus read at once: a menu and its submenus.
const MAX_POPUPS: usize = 6;

/// Menus and drop-downs open over `main`, front to back.
fn popup_windows(main: HWND) -> Vec<HWND> {
    let thread = unsafe { GetWindowThreadProcessId(main, None) };
    let mut found = Vec::new();
    // Going up from the window meets the nearest first; menus are always above it.
    let mut above = unsafe { GetWindow(main, GW_HWNDPREV) }.ok();
    for _ in 0..500 {
        let Some(h) = above.filter(|h| !h.is_invalid()) else {
            break;
        };
        if is_popup_of(h, main, thread) && !visible_frame(h).is_empty() {
            found.push(h);
            if found.len() == MAX_POPUPS {
                break;
            }
        }
        above = unsafe { GetWindow(h, GW_HWNDPREV) }.ok();
    }
    found.reverse();
    found
}

/// Title of the top window that owns `h` (a dialog's main window), or empty.
fn owner_title(h: HWND) -> String {
    let mut owner = None;
    let mut at = h;
    for _ in 0..4 {
        match unsafe { GetWindow(at, GW_OWNER) } {
            Ok(o) if !o.is_invalid() => {
                owner = Some(o);
                at = o;
            }
            _ => break,
        }
    }
    owner.map(window_text).unwrap_or_default()
}

fn describe(h: HWND) -> WindowInfo {
    let frame_pid = process_id(h);
    let mut pid = frame_pid;
    let mut name = process_name(pid);
    if name == "applicationframehost.exe"
        && let Some(app) = hosted_app_pid(h, frame_pid)
    {
        pid = app;
        name = process_name(app);
    }
    let dpi = unsafe { GetDpiForWindow(h) };
    let ex = unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32;
    WindowInfo {
        handle: h.0 as usize as u64,
        process_id: pid,
        process_name: name,
        title: window_text(h),
        class_name: class_name(h),
        owner_title: owner_title(h),
        rect: visible_frame(h),
        scale: if dpi > 0 { f64::from(dpi) / 96.0 } else { 1.0 },
        rtl_layout: ex & WS_EX_LAYOUTRTL.0 != 0,
        minimized: unsafe { IsIconic(h).as_bool() },
        elevated_above_us: elevated_above_us(pid),
    }
}

// ---------------------------------------------------------------- capture

struct Dc {
    window: Option<HWND>,
    dc: HDC,
}
impl Drop for Dc {
    fn drop(&mut self) {
        unsafe { ReleaseDC(self.window, self.dc) };
    }
}

struct MemDc(HDC);
impl Drop for MemDc {
    fn drop(&mut self) {
        let _ = unsafe { DeleteDC(self.0) };
    }
}

struct Dib {
    bitmap: HBITMAP,
    bits: *mut u8,
    width: i32,
    height: i32,
}
impl Drop for Dib {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(HGDIOBJ(self.bitmap.0)) };
    }
}

fn new_dib(dc: HDC, width: i32, height: i32) -> Result<Dib, SeeError> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down rows
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let bitmap = unsafe { CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) }
        .map_err(|e| os("CreateDIBSection", e))?;
    if bits.is_null() {
        return Err(SeeError::Os("CreateDIBSection returned no pixels".into()));
    }
    Ok(Dib {
        bitmap,
        bits: bits as *mut u8,
        width,
        height,
    })
}

/// Copies `crop` (relative to the DIB) out of a DIB, forcing alpha opaque.
fn copy_out(dib: &Dib, crop: Rect) -> Image {
    let crop = crop.intersection(&Rect::new(0, 0, dib.width, dib.height));
    let (w, h) = (crop.width() as usize, crop.height() as usize);
    let stride = dib.width as usize * 4;
    let src = unsafe { std::slice::from_raw_parts(dib.bits, stride * dib.height as usize) };
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let start = (crop.top as usize + y) * stride + crop.left as usize * 4;
        out.extend_from_slice(&src[start..start + w * 4]);
    }
    for px in out.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    Image {
        width: w as u32,
        height: h as u32,
        bgra: out,
    }
}

/// The window draws itself into our bitmap. Only this window is captured, so
/// overlays and other windows on top never appear.
fn print_window(h: HWND, frame: Rect) -> Result<Image, SeeError> {
    let mut wr = RECT::default();
    unsafe { GetWindowRect(h, &mut wr) }.map_err(|e| os("GetWindowRect", e))?;
    let whole = to_rect(wr);
    if whole.is_empty() {
        return Err(SeeError::WindowGone);
    }
    let screen = Dc {
        window: None,
        dc: unsafe { GetDC(None) },
    };
    let mem = MemDc(unsafe { CreateCompatibleDC(Some(screen.dc)) });
    let dib = new_dib(screen.dc, whole.width(), whole.height())?;
    let old = unsafe { SelectObject(mem.0, HGDIOBJ(dib.bitmap.0)) };
    let ok = unsafe { PrintWindow(h, mem.0, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)) }.as_bool();
    unsafe {
        let _ = GdiFlush();
        SelectObject(mem.0, old);
    }
    if !ok {
        return Err(SeeError::Os("PrintWindow refused".into()));
    }
    Ok(copy_out(&dib, frame.relative_to(&whole)))
}

/// Fallback: copy the window's area from the screen. Windows marked
/// WDA_EXCLUDEFROMCAPTURE (the overlay) are left out by the OS.
fn screen_copy(frame: Rect) -> Result<Image, SeeError> {
    let screen = Dc {
        window: None,
        dc: unsafe { GetDC(None) },
    };
    let mem = MemDc(unsafe { CreateCompatibleDC(Some(screen.dc)) });
    let dib = new_dib(screen.dc, frame.width(), frame.height())?;
    let old = unsafe { SelectObject(mem.0, HGDIOBJ(dib.bitmap.0)) };
    let r = unsafe {
        BitBlt(
            mem.0,
            0,
            0,
            frame.width(),
            frame.height(),
            Some(screen.dc),
            frame.left,
            frame.top,
            SRCCOPY | CAPTUREBLT,
        )
    };
    unsafe {
        let _ = GdiFlush();
        SelectObject(mem.0, old);
    }
    r.map_err(|e| os("BitBlt", e))?;
    Ok(copy_out(
        &dib,
        Rect::new(0, 0, frame.width(), frame.height()),
    ))
}

// ---------------------------------------------------------- UI Automation

fn control_type_name(id: i32) -> &'static str {
    const NAMES: [&str; 41] = [
        "Button",
        "Calendar",
        "CheckBox",
        "ComboBox",
        "Edit",
        "Hyperlink",
        "Image",
        "ListItem",
        "List",
        "Menu",
        "MenuBar",
        "MenuItem",
        "ProgressBar",
        "RadioButton",
        "ScrollBar",
        "Slider",
        "Spinner",
        "StatusBar",
        "Tab",
        "TabItem",
        "Text",
        "ToolBar",
        "ToolTip",
        "Tree",
        "TreeItem",
        "Custom",
        "Group",
        "Thumb",
        "DataGrid",
        "DataItem",
        "Document",
        "SplitButton",
        "Window",
        "Pane",
        "Header",
        "HeaderItem",
        "Table",
        "TitleBar",
        "Separator",
        "SemanticZoom",
        "AppBar",
    ];
    usize::try_from(id - 50000)
        .ok()
        .and_then(|i| NAMES.get(i).copied())
        .unwrap_or("Unknown")
}

fn bstr(r: windows::core::Result<BSTR>) -> String {
    r.map(|b| b.to_string()).unwrap_or_default()
}

fn flag(r: windows::core::Result<BOOL>) -> bool {
    r.map(|b| b.as_bool()).unwrap_or(false)
}

fn automation() -> Result<IUIAutomation, SeeError> {
    let a: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| os("CUIAutomation", e))?;
    // A hung app must not hang us: cap each cross-process call.
    if let Ok(a2) = a.cast::<IUIAutomation2>() {
        unsafe {
            let _ = a2.SetConnectionTimeout(2000);
            let _ = a2.SetTransactionTimeout(2000);
        }
    }
    Ok(a)
}

fn cache_request(a: &IUIAutomation) -> Result<IUIAutomationCacheRequest, SeeError> {
    let c = unsafe { a.CreateCacheRequest() }.map_err(|e| os("CreateCacheRequest", e))?;
    let props = [
        UIA_NamePropertyId,
        UIA_ControlTypePropertyId,
        UIA_BoundingRectanglePropertyId,
        UIA_IsOffscreenPropertyId,
        UIA_IsEnabledPropertyId,
        UIA_IsPasswordPropertyId,
        UIA_IsKeyboardFocusablePropertyId,
        UIA_AutomationIdPropertyId,
        UIA_ClassNamePropertyId,
        UIA_HelpTextPropertyId,
        UIA_IsValuePatternAvailablePropertyId,
    ];
    for p in props {
        unsafe { c.AddProperty(p) }.map_err(|e| os("AddProperty", e))?;
    }
    // Windows 10 1703 and later only; older systems just go without it.
    let _ = unsafe { c.AddProperty(UIA_FullDescriptionPropertyId) };
    Ok(c)
}

/// Value of a box, read live and only for non-password edits and combo boxes.
fn value_of(el: &IUIAutomationElement) -> Option<String> {
    let v: VARIANT = unsafe { el.GetCurrentPropertyValue(UIA_ValueValuePropertyId) }.ok()?;
    let s = BSTR::try_from(&v).ok()?.to_string();
    (!s.trim().is_empty()).then_some(s)
}

fn node_of(el: &IUIAutomationElement, depth: u32, parent: Option<usize>) -> UiNode {
    unsafe {
        let control_type = control_type_name(el.CachedControlType().map(|c| c.0).unwrap_or(0));
        let is_password = flag(el.CachedIsPassword());
        let has_value = el
            .GetCachedPropertyValue(UIA_IsValuePatternAvailablePropertyId)
            .ok()
            .and_then(|v| bool::try_from(&v).ok())
            .unwrap_or(false);
        let value = if !is_password && has_value && matches!(control_type, "Edit" | "ComboBox") {
            value_of(el)
        } else {
            None
        };
        UiNode {
            control_type: control_type.to_owned(),
            name: bstr(el.CachedName()),
            automation_id: bstr(el.CachedAutomationId()),
            class_name: bstr(el.CachedClassName()),
            help_text: bstr(el.CachedHelpText()),
            description: el
                .GetCachedPropertyValue(UIA_FullDescriptionPropertyId)
                .ok()
                .and_then(|v| BSTR::try_from(&v).ok())
                .map(|b| b.to_string())
                .unwrap_or_default(),
            value,
            rect: el
                .CachedBoundingRectangle()
                .map(to_rect)
                .unwrap_or_default(),
            enabled: flag(el.CachedIsEnabled()),
            offscreen: flag(el.CachedIsOffscreen()),
            is_password,
            keyboard_focusable: flag(el.CachedIsKeyboardFocusable()),
            depth,
            parent,
        }
    }
}

/// Web pages nest their controls deeper than apps do.
const WEB_DEPTH: u32 = 40;

/// Matches what a person can see now: controls that are not scrolled away.
fn on_screen(a: &IUIAutomation) -> Option<IUIAutomationCondition> {
    unsafe {
        let shown = a
            .CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))
            .ok()?;
        a.CreateAndCondition(&a.ControlViewCondition().ok()?, &shown)
            .ok()
    }
}

/// The on-screen children of a web page element, asked for in one call.
fn shown_children(
    el: &IUIAutomationElement,
    shown: &IUIAutomationCondition,
    cache: &IUIAutomationCacheRequest,
) -> Option<Vec<IUIAutomationElement>> {
    unsafe {
        let found = el
            .FindAllBuildCache(TreeScope_Children, shown, cache)
            .ok()?;
        let n = found.Length().ok()?;
        Some((0..n).filter_map(|i| found.GetElement(i).ok()).collect())
    }
}

/// Reads the tree breadth first. With `web`, whatever is inside a page
/// (`Document`) and scrolled out of view is left out at the source: a long article
/// has thousands of such elements, and they would use up the limits before the
/// part on screen is reached.
fn walk(h: HWND, limits: &WalkLimits, web: bool) -> Result<Vec<UiNode>, SeeError> {
    let a = automation()?;
    let cache = cache_request(&a)?;
    let shown = if web { on_screen(&a) } else { None };
    let walker = unsafe { a.ControlViewWalker() }.map_err(|e| os("ControlViewWalker", e))?;
    let root = unsafe { a.ElementFromHandle(h) }.map_err(|e| os("ElementFromHandle", e))?;
    let root = unsafe { root.BuildUpdatedCache(&cache) }.map_err(|e| os("BuildUpdatedCache", e))?;
    let deadline = Instant::now() + Duration::from_millis(limits.budget_ms);

    let mut nodes = vec![node_of(&root, 0, None)];
    let mut in_page = vec![false];
    let mut queue: VecDeque<(IUIAutomationElement, usize, u32)> = VecDeque::new();
    queue.push_back((root, 0, 0));
    while let Some((el, index, depth)) = queue.pop_front() {
        if depth >= limits.max_depth || nodes.len() >= limits.max_nodes || Instant::now() > deadline
        {
            continue;
        }
        // Do not descend into hidden, empty subtrees. Paint's open menus sit under a
        // `Window` that says it is hidden and empty, so those are looked into.
        if index > 0
            && nodes[index].offscreen
            && nodes[index].rect.is_empty()
            && nodes[index].control_type != "Window"
        {
            continue;
        }
        let page = in_page[index] || nodes[index].control_type == "Document";
        if page
            && let Some(shown) = &shown
            && let Some(found) = shown_children(&el, shown, &cache)
        {
            for c in found.into_iter().take(limits.max_children_per_node) {
                if nodes.len() >= limits.max_nodes || Instant::now() > deadline {
                    break;
                }
                nodes.push(node_of(&c, depth + 1, Some(index)));
                in_page.push(true);
                queue.push_back((c, nodes.len() - 1, depth + 1));
            }
            continue;
        }
        let mut child = unsafe { walker.GetFirstChildElementBuildCache(&el, &cache) }.ok();
        let mut count = 0usize;
        while let Some(c) = child {
            if count >= limits.max_children_per_node
                || nodes.len() >= limits.max_nodes
                || Instant::now() > deadline
            {
                break;
            }
            nodes.push(node_of(&c, depth + 1, Some(index)));
            in_page.push(page);
            let next = unsafe { walker.GetNextSiblingElementBuildCache(&c, &cache) }.ok();
            queue.push_back((c, nodes.len() - 1, depth + 1));
            child = next;
            count += 1;
        }
    }
    Ok(nodes)
}

/// How many groups above a pointed control are named in a lesson.
const MAX_CONTAINERS: usize = 4;

fn element_at(x: i32, y: i32) -> Result<Option<PointedElement>, SeeError> {
    let pt = POINT { x, y };
    let top = unsafe { WindowFromPoint(pt) };
    if top.is_invalid() {
        return Ok(None);
    }
    let mut root = unsafe { GetAncestor(top, GA_ROOT) };
    if root.is_invalid() {
        root = top;
    }
    let a = automation()?;
    let cache = cache_request(&a)?;
    let el = match unsafe { a.ElementFromPointBuildCache(pt, &cache) } {
        Ok(el) => el,
        Err(_) => return Ok(None),
    };
    let node = node_of(&el, 0, None);
    let walker = unsafe { a.ControlViewWalker() }.map_err(|e| os("ControlViewWalker", e))?;
    let mut containers = Vec::new();
    let mut parent = unsafe { walker.GetParentElementBuildCache(&el, &cache) }.ok();
    let mut hops = 0;
    while let Some(p) = parent {
        if containers.len() >= MAX_CONTAINERS || hops > 12 {
            break;
        }
        let up = node_of(&p, 0, None);
        if up.control_type == "Window" {
            break;
        }
        if !up.name.trim().is_empty() {
            containers.push(up.name);
        }
        parent = unsafe { walker.GetParentElementBuildCache(&p, &cache) }.ok();
        hops += 1;
    }
    Ok(Some(PointedElement {
        node,
        containers,
        window: root.0 as usize as u64,
        process_id: process_id(root),
    }))
}

// -------------------------------------------------------------------- OCR

fn ocr_engine(language: &str) -> Result<OcrEngine, SeeError> {
    let lang = Language::CreateLanguage(&HSTRING::from(language)).map_err(|e| os("Language", e))?;
    OcrEngine::TryCreateFromLanguage(&lang).map_err(|e| os("OcrEngine", e))
}

fn recognise(image: &Image, language: &str) -> Result<Vec<RawLine>, SeeError> {
    let engine = ocr_engine(language)?;
    let writer = DataWriter::new().map_err(|e| os("DataWriter", e))?;
    writer
        .WriteBytes(&image.bgra)
        .map_err(|e| os("WriteBytes", e))?;
    let buffer = writer.DetachBuffer().map_err(|e| os("DetachBuffer", e))?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        image.width as i32,
        image.height as i32,
    )
    .map_err(|e| os("SoftwareBitmap", e))?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .and_then(|op| op.join())
        .map_err(|e| os("RecognizeAsync", e))?;
    let mut out = Vec::new();
    for line in result.Lines().map_err(|e| os("Lines", e))? {
        let mut words = Vec::new();
        for word in line.Words().map_err(|e| os("Words", e))? {
            let text = word.Text().map(|t| t.to_string()).unwrap_or_default();
            let Ok(b) = word.BoundingRect() else { continue };
            words.push(OcrWord {
                text,
                rect: Rect::new(
                    b.X.floor() as i32,
                    b.Y.floor() as i32,
                    (b.X + b.Width).ceil() as i32,
                    (b.Y + b.Height).ceil() as i32,
                ),
            });
        }
        out.push(RawLine { words });
    }
    Ok(out)
}

// ------------------------------------------------------------------ trait

impl WindowReader for Backend {
    fn platform(&self) -> &'static str {
        "windows"
    }

    fn find_window(&self, target: Target) -> Result<Option<WindowInfo>, SeeError> {
        prepare_thread();
        match target {
            Target::Handle(handle) => {
                let h = hwnd(handle);
                if !unsafe { IsWindow(Some(h)) }.as_bool() {
                    return Err(SeeError::WindowGone);
                }
                Ok(Some(describe(h)))
            }
            Target::Foreground { skip_process } => {
                let fg = unsafe { GetForegroundWindow() };
                if fg.is_invalid() {
                    return Ok(None);
                }
                let mut h = unsafe { GetAncestor(fg, GA_ROOT) };
                if h.is_invalid() {
                    h = fg;
                }
                if SHELL_CLASSES.contains(&class_name(h).as_str()) {
                    return Ok(None);
                }
                if process_id(h) != skip_process {
                    return Ok(Some(describe(h)));
                }
                // Our own question box is in front: take the next app window down.
                let mut next = unsafe { GetWindow(h, GW_HWNDNEXT) }.ok();
                let mut steps = 0;
                while let Some(n) = next {
                    if steps > 500 {
                        break;
                    }
                    if is_app_window(n, skip_process) && !unsafe { IsIconic(n) }.as_bool() {
                        return Ok(Some(describe(n)));
                    }
                    next = unsafe { GetWindow(n, GW_HWNDNEXT) }.ok();
                    steps += 1;
                }
                Ok(None)
            }
        }
    }

    fn accessible_names(&self, window: &WindowInfo) -> Vec<String> {
        prepare_thread();
        let limits = WalkLimits {
            max_nodes: 20,
            max_depth: 1,
            ..WalkLimits::default()
        };
        walk(hwnd(window.handle), &limits, false)
            .map(|nodes| nodes.into_iter().map(|n| n.name).collect())
            .unwrap_or_default()
    }

    fn popups(&self, window: &WindowInfo) -> Vec<Popup> {
        prepare_thread();
        popup_windows(hwnd(window.handle))
            .into_iter()
            .map(|h| {
                let rect = visible_frame(h);
                let image = print_window(h, rect)
                    .ok()
                    .filter(|i| !crate::see::image::is_blank(i))
                    .or_else(|| screen_copy(rect).ok());
                Popup { rect, image }
            })
            .collect()
    }

    fn capture(&self, window: &WindowInfo) -> Result<Captured, SeeError> {
        prepare_thread();
        let h = hwnd(window.handle);
        if !unsafe { IsWindow(Some(h)) }.as_bool() {
            return Err(SeeError::WindowGone);
        }
        let frame = visible_frame(h);
        if frame.is_empty() {
            return Err(SeeError::WindowGone);
        }
        match print_window(h, frame) {
            Ok(img) if !crate::see::image::is_blank(&img) => Ok(Captured {
                image: img,
                from_screen: false,
            }),
            _ => Ok(Captured {
                image: screen_copy(frame)?,
                from_screen: true,
            }),
        }
    }

    fn accessibility_tree(
        &self,
        window: &WindowInfo,
        limits: &WalkLimits,
    ) -> Result<Vec<UiNode>, SeeError> {
        prepare_thread();
        let h = hwnd(window.handle);
        if !unsafe { IsWindow(Some(h)) }.as_bool() {
            return Err(SeeError::WindowGone);
        }
        let web = crate::see::is_browser(&window.process_name);
        let limits = WalkLimits {
            max_depth: if web {
                limits.max_depth.max(WEB_DEPTH)
            } else {
                limits.max_depth
            },
            ..limits.clone()
        };
        walk(h, &limits, web)
    }

    fn ocr_languages(&self) -> Vec<String> {
        prepare_thread();
        OcrEngine::AvailableRecognizerLanguages()
            .map(|langs| {
                langs
                    .into_iter()
                    .filter_map(|l| l.LanguageTag().ok().map(|t| t.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn ocr_max_dimension(&self) -> u32 {
        prepare_thread();
        OcrEngine::MaxImageDimension().unwrap_or(4096)
    }

    fn element_at(&self, x: i32, y: i32) -> Result<Option<PointedElement>, SeeError> {
        prepare_thread();
        element_at(x, y)
    }

    fn ocr(&self, image: &Image, language: &str) -> Result<Vec<RawLine>, SeeError> {
        prepare_thread();
        if !image.is_valid() {
            return Err(SeeError::Os("empty image".into()));
        }
        recognise(image, language)
    }
}

/// Live tests on a real Windows desktop (CI's windows-latest runner and the
/// developer's PC). They open small public test windows in this process, read
/// them back and close them. Nothing is clicked or typed.
#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, GetMessageW, MSG, PostThreadMessageW, TranslateMessage,
        WINDOW_EX_STYLE, WM_QUIT, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };
    use windows::core::w;

    use super::*;
    use crate::see::types::Status;
    use crate::see::{ReadOptions, read_window};

    /// A top-level window showing `caption` in large text, pumped on its own thread.
    struct TestWindow {
        handle: u64,
        thread_id: u32,
        join: Option<std::thread::JoinHandle<()>>,
    }

    impl TestWindow {
        fn open(caption: &str) -> Option<TestWindow> {
            let caption: Vec<u16> = caption.encode_utf16().chain([0]).collect();
            let (tx, rx) = mpsc::channel();
            let join = std::thread::spawn(move || unsafe {
                let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                let instance = GetModuleHandleW(None).ok();
                let made = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("BUTTON"),
                    windows::core::PCWSTR(caption.as_ptr()),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    120,
                    120,
                    520,
                    180,
                    None,
                    None,
                    instance.map(Into::into),
                    None,
                );
                let Ok(h) = made else {
                    let _ = tx.send(None);
                    return;
                };
                let _ = tx.send(Some((h.0 as usize as u64, GetCurrentThreadId())));
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            });
            let (handle, thread_id) = rx.recv().ok()??;
            // Let it paint.
            std::thread::sleep(Duration::from_millis(500));
            Some(TestWindow {
                handle,
                thread_id,
                join: Some(join),
            })
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            if let Some(j) = self.join.take() {
                let _ = j.join();
            }
        }
    }

    fn read(handle: u64) -> crate::see::types::Snapshot {
        // Fresh thread, like the app does.
        std::thread::spawn(move || {
            read_window(&Backend, Target::Handle(handle), &ReadOptions::default())
                .expect("window reads")
        })
        .join()
        .expect("reader thread")
    }

    #[test]
    fn reads_an_english_window_end_to_end() {
        let Some(win) = TestWindow::open("Save report") else {
            eprintln!("skipped: no desktop to open a window on");
            return;
        };
        let snap = read(win.handle);
        let info = snap.window.clone().expect("window info");
        assert_eq!(info.process_id, std::process::id());
        assert_eq!(info.title, "Save report");
        assert!(info.scale >= 1.0);
        assert!(!info.rect.is_empty());
        assert_ne!(snap.status, Status::Elevated);

        // Capture: this window only, the size of its visible frame, not blank.
        let img = snap.image.as_ref().expect("captured");
        assert_eq!(img.width as i32, info.rect.width());
        assert_eq!(img.height as i32, info.rect.height());
        assert!(!crate::see::image::is_blank(img));

        // UI Automation sees the caption.
        assert!(
            snap.nodes.iter().any(|n| n.name == "Save report"),
            "nodes: {:?}",
            snap.nodes
        );

        // OCR reads it, in screen pixels inside the window.
        if snap.ocr_languages.iter().any(|l| l.starts_with("en")) {
            let line = snap
                .ocr_lines
                .iter()
                .find(|l| l.text.to_lowercase().contains("save"))
                .unwrap_or_else(|| panic!("OCR lines: {:?}", snap.ocr_lines));
            assert!(info.rect.contains_rect(&line.rect), "{line:?} in {info:?}");
        } else {
            eprintln!("skipped OCR check: no English OCR on this machine");
        }
        assert!(
            snap.candidates.iter().any(|c| c.name.contains("Save")),
            "candidates: {:?}",
            snap.candidates
        );
    }

    #[test]
    fn reads_an_arabic_window() {
        let Some(win) = TestWindow::open("حفظ التقرير") else {
            eprintln!("skipped: no desktop to open a window on");
            return;
        };
        let snap = read(win.handle);
        assert!(
            snap.nodes.iter().any(|n| n.name == "حفظ التقرير"),
            "nodes: {:?}",
            snap.nodes
        );
        if snap.ocr_languages.iter().any(|l| l.starts_with("ar")) {
            let found = snap.ocr_lines.iter().any(|l| l.text.contains("حفظ"));
            assert!(found, "Arabic OCR lines: {:?}", snap.ocr_lines);
            let line = snap
                .ocr_lines
                .iter()
                .find(|l| l.text.contains("حفظ"))
                .unwrap();
            assert!(line.rtl);
            assert!(line.text.starts_with("حفظ"), "reading order: {}", line.text);
        } else {
            eprintln!("skipped Arabic OCR check: Arabic OCR pack not installed");
            assert!(
                snap.warnings
                    .iter()
                    .any(|w| w == "ocr_language_missing: ar")
            );
        }
    }

    #[test]
    fn foreground_skips_our_own_windows() {
        // With every window of this process skipped, whatever comes back is not ours.
        let r = std::thread::spawn(|| {
            Backend.find_window(Target::Foreground {
                skip_process: std::process::id(),
            })
        })
        .join()
        .expect("thread");
        if let Ok(Some(w)) = r {
            assert_ne!(w.process_id, std::process::id());
        }
    }

    #[test]
    fn gone_window_is_reported() {
        let r = Backend.find_window(Target::Handle(0xDEAD_BEEF));
        assert_eq!(r.unwrap_err(), SeeError::WindowGone);
    }

    #[test]
    fn control_type_names() {
        assert_eq!(control_type_name(50000), "Button");
        assert_eq!(control_type_name(50033), "Pane");
        assert_eq!(control_type_name(50040), "AppBar");
        assert_eq!(control_type_name(49999), "Unknown");
        assert_eq!(control_type_name(60000), "Unknown");
    }
}
