//! Platform boundary for `overlay`.
//!
//! Everything OS-specific lives below this line, one file per OS. The rest of
//! the app (brain, sidecar, UI) only sees the [`OverlayPlatform`] trait, so a macOS or
//! Linux backend is a new file here, not a rewrite. v0.1 ships Windows only.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use self::win::Backend;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use self::unsupported::Backend;

/// What the rest of the app may ask of the OS: it sets up overlay windows (click-through, no focus, per-monitor DPI).
/// Work packages add methods here, with plain cross-platform types.
pub trait OverlayPlatform {
    /// Short name of the backend, for logs and bug reports.
    fn platform(&self) -> &'static str;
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
}
