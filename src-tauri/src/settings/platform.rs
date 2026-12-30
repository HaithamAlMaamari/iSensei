//! Platform boundary for settings: open the OS page where languages (and their
//! OCR packs) are added, open a provider's key page in the browser, and open a folder
//! in the file manager. Windows only in v0.1; other OSes report "not supported".

use std::path::Path;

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

/// Opens a web page in the user's default browser.
#[cfg(windows)]
pub fn open_url(url: &str) -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("could not open the browser: {e}"))
}

#[cfg(not(windows))]
pub fn open_url(_url: &str) -> Result<(), String> {
    Err("opening links is not supported on this OS yet".into())
}

/// Opens a folder in the file manager.
#[cfg(windows)]
pub fn open_folder(folder: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("explorer.exe")
        .raw_arg(quoted(folder))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("could not open the folder: {e}"))
}

#[cfg(not(windows))]
pub fn open_folder(_folder: &Path) -> Result<(), String> {
    Err("opening folders is not supported on this OS yet".into())
}

/// The path as one argument for Explorer, which splits an unquoted one at commas.
/// `Command::arg` only adds quotes for spaces. A Windows path can't hold a quote.
#[cfg(any(windows, test))]
fn quoted(folder: &Path) -> std::ffi::OsString {
    let mut arg = std::ffi::OsString::from("\"");
    arg.push(folder);
    arg.push("\"");
    arg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_gets_the_folder_as_one_argument() {
        for path in [r"C:\Data\docs", r"C:\Team, HR\my docs", r"C:\فريق,دعم\docs"] {
            assert_eq!(quoted(Path::new(path)), *format!("\"{path}\""));
        }
    }
}
