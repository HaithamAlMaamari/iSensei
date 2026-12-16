"""File a live screen into the test set (run on Windows, public apps only).

Runs WP2's ``see_dump`` example with ``--image``, which refuses any app that is not a
public demo app and greys out password fields. Then it keeps the screenshot and the
candidate list, removes the window handle and process id, and writes::

    pointing/screens/<app>/<state>.<ui>/screen.toml, dump.json, image.png

Nothing here clicks or types: the person sets the screen up by hand.
"""

from __future__ import annotations

import base64
import datetime as dt
import io
import json
import platform
import re
import shutil
import subprocess
import tempfile
from pathlib import Path
from typing import Any

from PIL import Image, ImageDraw

from isensei_bench.load import TestSet
from isensei_bench.match import near_misses, resolve
from isensei_bench.model import Screen

REPO = Path(__file__).resolve().parents[3]
_DATA_URI = re.compile(r'href="data:image/png;base64,([A-Za-z0-9+/=]+)"')


class CaptureError(Exception):
    pass


def png_from_svg(svg: str) -> bytes | None:
    m = _DATA_URI.search(svg)
    return base64.b64decode(m.group(1)) if m else None


def scrub(dump: dict[str, Any]) -> dict[str, Any]:
    """Drop what identifies this machine or session; keep what the pointer needs."""
    dump = json.loads(json.dumps(dump))
    window = dump.get("window") or {}
    window["handle"] = 0
    window["process_id"] = 0
    dump["window"] = window
    return dump


_EMAIL = re.compile(r"[\w.+-]+@[\w-]+(\.[\w-]+)+")
HIDDEN = "[hidden]"


def _hit(text: str, needles: list[str]) -> bool:
    low = text.casefold()
    return bool(_EMAIL.search(text)) or any(n.casefold() in low for n in needles if n)


def _strings(value: Any) -> list[str]:
    """Every string inside a candidate field (names, nearby text, OCR text, containers)."""
    if isinstance(value, str):
        return [value]
    if isinstance(value, dict):
        return [s for v in value.values() for s in _strings(v)]
    if isinstance(value, list):
        return [s for v in value for s in _strings(v)]
    return []


def _blank(value: Any) -> Any:
    """Replace every non-empty string inside a field, keep numbers and flags."""
    if isinstance(value, str):
        return HIDDEN if value else ""
    if isinstance(value, dict):
        return {k: _blank(v) for k, v in value.items()}
    if isinstance(value, list):
        return [_blank(v) for v in value]
    return value


def redact(
    dump: dict[str, Any], png: bytes, texts: list[str], marks: list[int]
) -> tuple[dict[str, Any], bytes, int]:
    """Hide personal text the app shows (Settings lists the account name and email).

    Any candidate or OCR line whose text contains one of ``texts`` (case ignored), looks
    like an email address, or whose mark id is in ``marks`` has its text replaced and
    its box painted grey in the screenshot. Returns the new dump, PNG and boxes hidden.
    """
    dump = json.loads(json.dumps(dump))
    boxes: list[dict[str, Any]] = []
    for c in dump.get("candidates") or []:
        hit = int(c.get("id", -1)) in marks or any(_hit(t, texts) for t in _strings(c))
        if hit:
            for key, value in list(c.items()):
                if key not in ("id", "rect", "control_type", "source", "script"):
                    c[key] = _blank(value)
            c["masked"] = True
            if c.get("rect"):
                boxes.append(c["rect"])
    for line in dump.get("ocr_lines") or []:
        if _hit(str(line.get("text") or ""), texts):
            line["text"] = HIDDEN
            line["words"] = []
            if line.get("rect"):
                boxes.append(line["rect"])
    window = dump.get("window") or {}
    if _hit(str(window.get("title") or ""), texts):
        window["title"] = HIDDEN
    if not boxes:
        return dump, png, 0
    img = Image.open(io.BytesIO(png)).convert("RGB")
    rect = window.get("rect") or {}
    width = int(rect.get("right", 0)) - int(rect.get("left", 0))
    k = img.width / width if width > 0 else 1.0
    draw = ImageDraw.Draw(img)
    for b in boxes:
        draw.rectangle(
            [
                int(b["left"] * k) - 2,
                int(b["top"] * k) - 2,
                int(b["right"] * k) + 2,
                int(b["bottom"] * k) + 2,
            ],
            fill=(128, 128, 128),
        )
    out = io.BytesIO()
    img.save(out, format="PNG")
    return dump, out.getvalue(), len(boxes)


def _toml_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", " ") + '"'


def screen_toml(
    app: str, state: str, ui: str, dump: dict[str, Any], note: str, app_version: str
) -> str:
    window = dump.get("window") or {}
    size = dump.get("image_size") or [0, 0]
    lines = [
        f"app = {_toml_str(app)}",
        f"state = {_toml_str(state)}",
        f"ui = {_toml_str(ui)}",
        f"captured = {_toml_str(dt.date.today().isoformat())}",
        f"process = {_toml_str(str(window.get('process_name', '')))}",
        f"title = {_toml_str(str(window.get('title', '')))}",
        f"image_size = [{int(size[0])}, {int(size[1])}]",
        f"scale = {float(window.get('scale') or 1.0)}",
        f"rtl_layout = {'true' if window.get('rtl_layout') else 'false'}",
        f"candidates = {len(dump.get('candidates') or [])}",
        f"os = {_toml_str(platform.platform())}",
    ]
    if app_version:
        lines.append(f"app_version = {_toml_str(app_version)}")
    if note:
        lines.append(f"note = {_toml_str(note)}")
    return "\n".join(lines) + "\n"


def run_see_dump(delay: int, out: Path) -> tuple[Path, Path]:
    cargo = shutil.which("cargo")
    if cargo is None:
        raise CaptureError("cargo not found: install Rust (see the README)")
    cmd = [
        cargo,
        "run",
        "--quiet",
        "--example",
        "see_dump",
        "--",
        "--delay",
        str(delay),
        "--image",
        "--out",
        str(out),
    ]
    proc = subprocess.run(cmd, cwd=REPO / "src-tauri", check=False)  # noqa: S603
    if proc.returncode != 0:
        raise CaptureError(f"see_dump failed (exit {proc.returncode})")
    jsons = sorted(out.glob("*.json"), key=lambda p: p.stat().st_mtime)
    if not jsons:
        raise CaptureError("see_dump wrote no JSON")
    j = jsons[-1]
    return j, j.with_suffix(".svg")


def file_screen(
    ts: TestSet,
    app: str,
    state: str,
    ui: str,
    dump_path: Path,
    svg_path: Path | None,
    dest_root: Path,
    note: str = "",
    app_version: str = "",
    redact_texts: list[str] | None = None,
    redact_marks: list[int] | None = None,
) -> Path:
    st = ts.states.get((app, state))
    if st is None:
        raise CaptureError(f"unknown state {app}/{state}")
    dump = json.loads(dump_path.read_text(encoding="utf-8"))
    window = dump.get("window") or {}
    proc = str(window.get("process_name") or "")
    if st.processes and proc not in st.processes:
        raise CaptureError(
            f"the window in front was {proc or 'nothing'!r}, "
            f"not {app} ({', '.join(st.processes)}). "
            "Click into the app during the delay."
        )
    if dump.get("status") not in ("ok", "text_only"):
        raise CaptureError(f"window read with status {dump.get('status')!r}; nothing filed")
    png = None
    if svg_path is not None and svg_path.is_file():
        png = png_from_svg(svg_path.read_text(encoding="utf-8"))
    if png is None:
        raise CaptureError("no screenshot in the SVG (was --image refused?)")
    clean, png, hidden = redact(scrub(dump), png, redact_texts or [], redact_marks or [])
    if hidden:
        print(f"hid {hidden} box(es) of personal text; check image.png by eye")
    dest = dest_root / app / f"{state}.{ui}"
    dest.mkdir(parents=True, exist_ok=True)
    (dest / "dump.json").write_text(
        json.dumps(clean, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n"
    )
    (dest / "image.png").write_bytes(png)
    (dest / "screen.toml").write_text(
        screen_toml(app, state, ui, clean, note, app_version), encoding="utf-8", newline="\n"
    )
    return dest


def capture(
    ts: TestSet,
    app: str,
    state: str,
    ui: str,
    delay: int,
    dest_root: Path,
    note: str,
    app_version: str,
    redact_texts: list[str] | None = None,
    redact_marks: list[int] | None = None,
) -> Path:
    with tempfile.TemporaryDirectory(prefix="isensei-capture-") as tmp:
        j, svg = run_see_dump(delay, Path(tmp))
        return file_screen(
            ts, app, state, ui, j, svg, dest_root, note, app_version, redact_texts, redact_marks
        )


def resolve_report(ts: TestSet, screen: Screen) -> list[str]:
    """For every target the screen's items use: which marks match it, or near misses."""
    lines = [f"{screen.key}: {len(screen.candidates)} candidates"]
    used: dict[str, list[str]] = {}
    for it in ts.items:
        if it.app == screen.app and it.state == screen.state and screen.ui in it.ui:
            for t in it.targets:
                used.setdefault(t, []).append(it.id)
    missing = 0
    for tid in sorted(used):
        target = ts.targets[(screen.app, tid)]
        ids = resolve(target, screen)
        if ids:
            names = {str((screen.candidate(i) or {}).get("name", "")) for i in ids}
            lines.append(f"  ok      {tid}: marks {ids} {sorted(names)}")
            continue
        missing += 1
        lines.append(
            f"  MISSING {tid} ({', '.join(target.types) or 'any type'} named "
            f"{list(target.names.get(screen.ui, ()))}), used by {len(used[tid])} item(s)"
        )
        for c in near_misses(target, screen):
            lines.append(f"            maybe #{c['id']} {c.get('control_type')} {c.get('name')!r}")
    lines.append(f"  {len(used) - missing} of {len(used)} targets found")
    return lines
