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


def test_redact_hides_personal_text_and_paints_it_over() -> None:
    import io

    from PIL import Image

    from isensei_bench.capture import HIDDEN, redact

    img = Image.new("RGB", (100, 50), (255, 255, 255))
    buf = io.BytesIO()
    img.save(buf, format="PNG")

    def box(left: int, top: int) -> dict[str, int]:
        return {"left": left, "top": top, "right": left + 20, "bottom": top + 10}

    dump = {
        "window": {"title": "Settings", "rect": {"left": 0, "top": 0, "right": 100, "bottom": 50}},
        "candidates": [
            {"id": 1, "name": "Sam", "nearby_text": "Sam Example", "rect": box(10, 10)},
            {"id": 2, "name": "Display", "rect": box(40, 10)},
            {"id": 3, "name": "", "rect": box(70, 30)},
        ],
        "ocr_lines": [
            {"text": "sam@example.com", "rect": {"left": 10, "top": 30, "right": 50, "bottom": 40}}
        ],
    }
    out, png, n = redact(dump, buf.getvalue(), ["sam example"], [3])
    assert n == 3
    names = [c["name"] for c in out["candidates"]]
    assert names == [HIDDEN, "Display", ""]
    assert "Sam" not in json.dumps(out)
    assert out["ocr_lines"][0]["text"] == HIDDEN
    shot = Image.open(io.BytesIO(png)).convert("RGB")
    assert shot.getpixel((20, 15)) == (128, 128, 128)
    assert shot.getpixel((50, 15)) == (255, 255, 255)
    assert shot.getpixel((75, 35)) == (128, 128, 128)
