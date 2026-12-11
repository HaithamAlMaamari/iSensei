"""Filing a see_dump output as a screen (the part that runs without Windows)."""

from __future__ import annotations

import base64
import json
from pathlib import Path

import pytest

from isensei_bench.capture import CaptureError, file_screen, png_from_svg, resolve_report, scrub
from isensei_bench.load import TestSet, load_testset
from isensei_bench.synthetic import build_dump, png
from isensei_bench.validate import validate


def fake_see_dump(tmp: Path, ts: TestSet, process: str = "soffice.bin") -> tuple[Path, Path]:
    dump = build_dump(ts, "calc", "sort", "en")
    dump["window"].update({"process_name": process, "handle": 1234, "process_id": 99})
    j = tmp / "soffice_bin-1.json"
    j.write_text(json.dumps(dump), encoding="utf-8")
    uri = base64.b64encode(png(8, 4)).decode()
    svg = tmp / "soffice_bin-1.svg"
    svg.write_text(
        f'<svg><image href="data:image/png;base64,{uri}" x="0"/></svg>', encoding="utf-8"
    )
    return j, svg


def test_png_from_svg_and_scrub() -> None:
    raw = png(2, 2)
    svg = f'<svg><image href="data:image/png;base64,{base64.b64encode(raw).decode()}"/></svg>'
    assert png_from_svg(svg) == raw
    assert png_from_svg("<svg/>") is None
    clean = scrub({"window": {"handle": 5, "process_id": 6, "title": "t"}})
    assert clean["window"] == {"handle": 0, "process_id": 0, "title": "t"}


def test_file_screen_writes_a_valid_screen(tmp_path: Path, real: TestSet) -> None:
    j, svg = fake_see_dump(tmp_path, real)
    dest_root = tmp_path / "screens"
    dest = file_screen(
        real, "calc", "sort", "en", j, svg, dest_root, app_version="LibreOffice 25.8"
    )
    assert (dest / "image.png").read_bytes().startswith(b"\x89PNG")
    dump = json.loads((dest / "dump.json").read_text(encoding="utf-8"))
    assert dump["window"]["handle"] == 0 and dump["window"]["process_id"] == 0
    ts = load_testset(screens_root=dest_root)
    assert ("calc", "sort", "en") in ts.screens
    assert validate(ts).errors == []
    lines = resolve_report(ts, ts.screens[("calc", "sort", "en")])
    assert "MISSING" not in "\n".join(lines)


def test_file_screen_refuses_other_apps(tmp_path: Path, real: TestSet) -> None:
    j, svg = fake_see_dump(tmp_path, real, process="outlook.exe")
    with pytest.raises(CaptureError, match="not calc"):
        file_screen(real, "calc", "sort", "en", j, svg, tmp_path / "screens")


def test_resolve_report_suggests_near_misses(tmp_path: Path, real: TestSet) -> None:
    j, svg = fake_see_dump(tmp_path, real)
    dump = json.loads(j.read_text(encoding="utf-8"))
    for c in dump["candidates"]:
        if c["name"] == "Ascending":
            c["name"] = "Ascending order"
    j.write_text(json.dumps(dump), encoding="utf-8")
    dest_root = tmp_path / "screens"
    file_screen(real, "calc", "sort", "en", j, svg, dest_root)
    ts = load_testset(screens_root=dest_root)
    text = "\n".join(resolve_report(ts, ts.screens[("calc", "sort", "en")]))
    assert "MISSING so_asc" in text and "Ascending order" in text
