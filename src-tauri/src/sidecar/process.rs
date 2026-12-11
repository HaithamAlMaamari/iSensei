//! Find, start and stop the sidecar process.
//!
//! Where the sidecar comes from, first match wins:
//! 1. `ISENSEI_SIDECAR`: path to a sidecar executable (for testing a build).
//! 2. `isensei-sidecar[.exe]` next to the app's own executable (installed builds; WP9
//!    adds it to `bundle.externalBin`).
//! 3. Debug builds only: `uv run python -m isensei_sidecar` in the repo's `sidecar/`.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread;

use super::rpc::{RpcClient, SidecarError};

const ENV_OVERRIDE: &str = "ISENSEI_SIDECAR";
const EXE_NAME: &str = if cfg!(windows) {
    "isensei-sidecar.exe"
} else {
    "isensei-sidecar"
};

/// How to start the sidecar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
}

/// Work out how to start the sidecar on this machine.
pub fn resolve_launch() -> Result<Launch, SidecarError> {
    if let Some(path) = std::env::var_os(ENV_OVERRIDE) {
        return Ok(Launch {
            program: path.into(),
            args: vec![],
            cwd: None,
        });
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        let bundled = dir.join(EXE_NAME);
        if bundled.is_file() {
            return Ok(Launch {
                program: bundled,
                args: vec![],
                cwd: None,
            });
        }
    }
    dev_launch()
}

#[cfg(debug_assertions)]
fn dev_launch() -> Result<Launch, SidecarError> {
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("sidecar");
    Ok(Launch {
        program: "uv".into(),
        args: [
            "run",
            "--locked",
            "--quiet",
            "python",
            "-m",
            "isensei_sidecar",
        ]
        .map(String::from)
        .to_vec(),
        cwd: Some(project),
    })
}

#[cfg(not(debug_assertions))]
fn dev_launch() -> Result<Launch, SidecarError> {
    Err(SidecarError::NotStarted {
        message: format!("{EXE_NAME} not found next to the app"),
    })
}

/// A running sidecar. Killed when dropped; it also exits by itself when its
/// stdin closes, so it never outlives the app.
pub struct Sidecar {
    child: Mutex<Child>,
    pub client: RpcClient,
}

impl Sidecar {
    pub fn spawn(launch: &Launch) -> Result<Self, SidecarError> {
        let mut command = Command::new(&launch.program);
        command
            .args(&launch.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Python must read and write UTF-8 on the pipes (Arabic text).
            .env("PYTHONUTF8", "1")
            .env("PYTHONIOENCODING", "utf-8");
        if let Some(cwd) = &launch.cwd {
            command.current_dir(cwd);
        }
        hide_console_window(&mut command);

        let mut child = command.spawn().map_err(|err| SidecarError::NotStarted {
            message: format!("{}: {err}", launch.program.display()),
        })?;
        let stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");

        // The sidecar's logs are already redacted; pass them through to ours.
        thread::Builder::new()
            .name("sidecar-stderr".into())
            .spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    eprintln!("[sidecar] {line}");
                }
            })
            .expect("spawn sidecar stderr thread");

        Ok(Self {
            child: Mutex::new(child),
            client: RpcClient::new(BufReader::new(stdout), stdin),
        })
    }

    pub fn is_running(&self) -> bool {
        let mut child = self.child.lock().unwrap_or_else(|p| p.into_inner());
        self.client.is_alive() && matches!(child.try_wait(), Ok(None))
    }
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        let child = self.child.get_mut().unwrap_or_else(|p| p.into_inner());
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Stop Windows from flashing a console window for the child process.
#[cfg(windows)]
fn hide_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console_window(_command: &mut Command) {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;

    /// Starts the real Python sidecar with `uv`. Run with `cargo test -- --ignored`
    /// on a machine with uv (CI's Rust job has no Python set up).
    #[test]
    #[ignore = "needs uv and the sidecar's Python environment"]
    fn real_sidecar_answers_over_stdio() {
        let launch = resolve_launch().expect("launch");
        let sidecar = Sidecar::spawn(&launch).expect("spawn");
        let t = Duration::from_secs(60);
        let pong = sidecar.client.call("system.ping", json!({}), t).unwrap();
        assert_eq!(pong["version"], env!("CARGO_PKG_VERSION"));

        // A role that does not exist fails cleanly, with Arabic text intact.
        let reply = sidecar
            .client
            .call(
                "models.ask",
                json!({"roles": ["nobody"], "request": {"messages": [
                    {"role": "user", "content": "أين زر الحفظ؟"}]}}),
                t,
            )
            .unwrap();
        assert_eq!(reply["results"]["nobody"]["error"]["code"], "config");
        assert!(sidecar.is_running());
    }
}
