//! Debug tool for WP2 ("see one window"). Not part of the app.
//!
//! Reads the app window in front after a short delay and writes:
//! - `<app>-<time>.json`: window, status, warnings, timings, candidates, OCR lines
//! - `<app>-<time>.svg`: the numbered candidate boxes, to check by eye
//!
//! Run on Windows, then click into the app you want to read:
//!
//! ```text
//! cd src-tauri
//! cargo run --example see_dump -- --delay 5
//! cargo run --example see_dump -- --delay 5 --image   # public demo apps only
//! ```
//!
//! `--image` puts the screenshot under the boxes. It is refused unless the window
//! belongs to a public demo app (Notepad, Paint, Settings, Calculator, LibreOffice),
//! password fields are painted over first, and files go to `debug-captures/`,
//! which git ignores. Never share dumps of real work.

use std::io::Write as _;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use isensei_lib::see::dump::{DebugDump, svg};
use isensei_lib::see::platform::Target;
use isensei_lib::see::types::Image;
use isensei_lib::see::{ReadOptions, read_window_blocking};

/// Apps whose screenshots may go into a dump: public apps only.
const PUBLIC_DEMO_APPS: &[&str] = &[
    "notepad.exe",
    "mspaint.exe",
    "systemsettings.exe",
    "calculatorapp.exe",
    "calc.exe",
    "soffice.bin",
    "soffice.exe",
    "scalc.exe",
];

/// Browsers can show anything, so their picture needs `--public-page` too: the person
/// says the page is public and the browser profile holds nothing personal.
const BROWSERS: &[&str] = &["chrome.exe"];

struct Args {
    delay: u64,
    out: PathBuf,
    image: bool,
    public_page: bool,
    handle: Option<u64>,
    no_ocr: bool,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        delay: 3,
        out: PathBuf::from("debug-captures"),
        image: false,
        public_page: false,
        handle: None,
        no_ocr: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--delay" => {
                a.delay = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or("--delay needs seconds")?
            }
            "--out" => a.out = PathBuf::from(it.next().ok_or("--out needs a folder")?),
            "--image" => a.image = true,
            "--public-page" => a.public_page = true,
            "--no-ocr" => a.no_ocr = true,
            "--handle" => {
                a.handle = Some(
                    it.next()
                        .and_then(|v| v.parse().ok())
                        .ok_or("--handle needs a number")?,
                )
            }
            "-h" | "--help" => {
                return Err(
                    "usage: see_dump [--delay SECONDS] [--out FOLDER] [--image] [--public-page] [--no-ocr] [--handle HWND]"
                        .into(),
                );
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(a)
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn png_data_uri(img: &Image) -> Result<String, String> {
    let mut rgba = img.bgra.clone();
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, img.width, img.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&rgba).map_err(|e| e.to_string())?;
    }
    Ok(format!("data:image/png;base64,{}", base64(&bytes)))
}

fn main() {
    let args = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if args.handle.is_none() && args.delay > 0 {
        println!(
            "Click into the app to read. Reading in {} seconds...",
            args.delay
        );
        let _ = std::io::stdout().flush();
        std::thread::sleep(Duration::from_secs(args.delay));
    }
    let target = match args.handle {
        Some(h) => Target::Handle(h),
        None => Target::Foreground {
            skip_process: std::process::id(),
        },
    };
    let opts = ReadOptions {
        skip_ocr: args.no_ocr,
        keep_image: args.image,
        ..ReadOptions::default()
    };
    let snap = match read_window_blocking(target, opts, Duration::from_secs(30)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("could not read the window: {e}");
            std::process::exit(1);
        }
    };
    let dump = DebugDump::from_snapshot(&snap);
    let app = snap
        .window
        .as_ref()
        .map(|w| w.process_name.trim_end_matches(".exe").replace('.', "_"))
        .unwrap_or_else(|| "none".into());
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stem = format!("{app}-{stamp}");

    let background = match (&snap.image, &snap.window) {
        (Some(img), Some(w))
            if PUBLIC_DEMO_APPS.contains(&w.process_name.as_str())
                || (args.public_page && BROWSERS.contains(&w.process_name.as_str())) =>
        {
            match png_data_uri(img) {
                Ok(uri) => Some(uri),
                Err(e) => {
                    eprintln!("could not encode the image: {e}");
                    None
                }
            }
        }
        (Some(_), Some(w)) => {
            eprintln!(
                "--image refused: {} is not a public demo app. Writing boxes only.",
                w.process_name
            );
            None
        }
        _ => None,
    };

    if let Err(e) = std::fs::create_dir_all(&args.out) {
        eprintln!("could not create {}: {e}", args.out.display());
        std::process::exit(1);
    }
    let json_path = args.out.join(format!("{stem}.json"));
    let svg_path = args.out.join(format!("{stem}.svg"));
    let json = serde_json::to_string_pretty(&dump).expect("dump serialises");
    std::fs::write(&json_path, json).expect("write json");
    if snap.window.is_some() {
        std::fs::write(
            &svg_path,
            svg(&snap.view(), &snap.candidates, background.as_deref()),
        )
        .expect("write svg");
    }

    // Summary on the console.
    println!("platform: {}  status: {:?}", dump.platform, dump.status);
    if let Some(w) = &dump.window {
        println!(
            "window: {} | {} | {}x{} at ({}, {}) scale {:.2}{}",
            w.process_name,
            w.title,
            w.rect.width(),
            w.rect.height(),
            w.rect.left,
            w.rect.top,
            w.scale,
            if w.rtl_layout { " RTL" } else { "" }
        );
    }
    println!("ocr languages installed: {:?}", dump.ocr_languages);
    println!(
        "nodes {}  ocr lines {}  candidates {} (uia {}, ocr {}, masked {})",
        dump.counts.accessibility_nodes,
        dump.counts.ocr_lines,
        dump.counts.candidates,
        dump.counts.from_accessibility,
        dump.counts.from_ocr,
        dump.counts.masked
    );
    println!("timings ms: {:?}", dump.timings_ms);
    for w in &dump.warnings {
        println!("warning: {w}");
    }
    for c in dump.candidates.iter().take(40) {
        println!(
            "  #{:<3} {:<11} {:<4} {}{}",
            c.id,
            c.control_type,
            format!("{:?}", c.source).to_lowercase(),
            c.name,
            if c.nearby_text.is_empty() {
                String::new()
            } else {
                format!("  (near: {})", c.nearby_text.join("; "))
            }
        );
    }
    if dump.candidates.len() > 40 {
        println!("  ... {} more in the JSON", dump.candidates.len() - 40);
    }
    println!("wrote {}", json_path.display());
    if snap.window.is_some() {
        println!("wrote {}", svg_path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
