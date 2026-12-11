//! Platform boundary for settings: open the OS page where languages (and their
//! OCR packs) are added. Windows only in v0.1; other OSes report "not supported".

#[cfg(windows)]
pub const CAN_OPEN_LANGUAGE_SETTINGS: bool = true;
#[cfg(not(windows))]
pub const CAN_OPEN_LANGUAGE_SETTINGS: bool = false;

/// Opens Settings > Time & language > Language & region. The user adds Arabic
/// there; iSensei does not change system settings itself.
#[cfg(windows)]
pub fn open_language_settings() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:regionlanguage")
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("could not open Windows Settings: {e}"))
}

#[cfg(not(windows))]
pub fn open_language_settings() -> Result<(), String> {
    Err("opening language settings is not supported on this OS yet".into())
}
