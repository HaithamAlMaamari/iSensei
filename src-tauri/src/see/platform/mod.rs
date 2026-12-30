//! Platform boundary for `see`.
//!
//! Everything OS-specific lives below this line, one file per OS. The rest of
//! the app (brain, sidecar, UI) only sees the [`WindowReader`] trait, so a macOS or
//! Linux backend is a new file here, not a rewrite. v0.1 ships Windows only.
//!
//! Mapping for later: UI Automation ↔ macOS Accessibility (AXUIElement) ↔ AT-SPI;
//! PrintWindow / Windows.Graphics.Capture ↔ ScreenCaptureKit ↔ PipeWire portal;
//! Windows.Media.Ocr ↔ Apple Vision ↔ RapidOCR.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use self::win::Backend;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use self::unsupported::Backend;

use super::ocr::RawLine;
use super::popups::Popup;
use super::types::{Image, UiNode, WindowInfo};

/// Which window to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The app window in front. Windows of process `skip_process` (iSensei itself)
    /// are passed over, so the question box never hides the app it asks about.
    Foreground { skip_process: u32 },
    /// A specific window by its opaque handle (tests and the debug tool).
    Handle(u64),
}

/// Limits for the accessibility tree walk. Quality over speed, but a hung app
/// must never hang iSensei.
#[derive(Debug, Clone)]
pub struct WalkLimits {
    pub max_nodes: usize,
    pub max_depth: u32,
    pub max_children_per_node: usize,
    pub budget_ms: u64,
}

impl Default for WalkLimits {
    fn default() -> Self {
        Self {
            max_nodes: 3000,
            max_depth: 25,
            max_children_per_node: 400,
            budget_ms: 3000,
        }
    }
}

/// The control under a screen point, for recording a lesson. Plain types only.
#[derive(Debug, Clone)]
pub struct PointedElement {
    /// The control itself. Password values are never read.
    pub node: UiNode,
    /// Names of the groups, menus or rows it sits in, nearest first.
    pub containers: Vec<String>,
    /// Opaque handle of the top-level window it belongs to (a menu or dialog may be
    /// its own window).
    pub window: u64,
    pub process_id: u32,
}

/// A window image and how it was taken.
#[derive(Debug, Clone)]
pub struct Captured {
    pub image: Image,
    /// Taken from the screen instead of the window itself, so anything on top of
    /// the window (other than windows excluded from capture) is in it.
    pub from_screen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeeError {
    /// This OS has no backend yet.
    NotSupported,
    /// The window went away while reading.
    WindowGone,
    /// An OS call failed. The text never holds window content.
    Os(String),
}

impl std::fmt::Display for SeeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SeeError::NotSupported => {
                write!(f, "reading app windows is not supported on this OS yet")
            }
            SeeError::WindowGone => write!(f, "the window closed while reading it"),
            SeeError::Os(m) => write!(f, "OS call failed: {m}"),
        }
    }
}

impl std::error::Error for SeeError {}

/// What the rest of the app may ask of the OS: it reads one app window (capture,
/// accessibility tree, OCR). Plain cross-platform types only.
///
/// Calls are blocking and may be slow; run them off the UI thread. Each call may
/// be made from a fresh thread.
pub trait WindowReader {
    /// Short name of the backend, for logs and bug reports.
    fn platform(&self) -> &'static str;

    /// Finds the window to read. `Ok(None)` when no app window is in front.
    fn find_window(&self, target: Target) -> Result<Option<WindowInfo>, SeeError>;

    /// The names the window and the panes directly in it give accessibility tools,
    /// which may say more than its title (Chrome marks Incognito only there). Empty
    /// when they can't be read.
    fn accessible_names(&self, window: &WindowInfo) -> Vec<String> {
        let _ = window;
        Vec::new()
    }

    /// Menus and drop-downs open over this window, front to back. They are windows of
    /// their own, so [`WindowReader::capture`] does not have them. Never another app's.
    fn popups(&self, window: &WindowInfo) -> Vec<Popup> {
        let _ = window;
        Vec::new()
    }

    /// Captures only this window, never the whole screen. Overlay windows must
    /// not appear in it.
    fn capture(&self, window: &WindowInfo) -> Result<Captured, SeeError>;

    /// Walks the window's accessibility tree, parents before children. Node 0 is
    /// the window itself. Password values are never read, and names go through
    /// [`crate::privacy::without_folders`], here and in [`WindowReader::element_at`].
    fn accessibility_tree(
        &self,
        window: &WindowInfo,
        limits: &WalkLimits,
    ) -> Result<Vec<UiNode>, SeeError>;

    /// Installed OCR languages as BCP-47 tags (e.g. `en-US`, `ar-SA`).
    fn ocr_languages(&self) -> Vec<String>;

    /// Largest image side the OCR engine accepts.
    fn ocr_max_dimension(&self) -> u32;

    /// Reads text in `image` with the `language` engine. Boxes are in the image's
    /// own pixels; word order within a line may be screen order.
    fn ocr(&self, image: &Image, language: &str) -> Result<Vec<RawLine>, SeeError>;

    /// [`WindowReader::ocr`] in each of these languages, in their order.
    fn ocr_each(&self, image: &Image, languages: &[String]) -> Vec<Result<Vec<RawLine>, SeeError>> {
        languages.iter().map(|l| self.ocr(image, l)).collect()
    }

    /// The control under screen point (`x`, `y`) in physical pixels, or `Ok(None)`
    /// when there is none. Used while the person records a lesson, and to check that
    /// nothing covers a control before pointing at it.
    fn element_at(&self, x: i32, y: i32) -> Result<Option<PointedElement>, SeeError> {
        let _ = (x, y);
        Err(SeeError::NotSupported)
    }
}

/// The backend for the OS this build targets.
pub fn backend() -> Backend {
    Backend
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_names_its_platform() {
        assert!(!backend().platform().is_empty());
    }

    #[test]
    fn errors_read_plainly() {
        assert!(SeeError::NotSupported.to_string().contains("not supported"));
    }
}
