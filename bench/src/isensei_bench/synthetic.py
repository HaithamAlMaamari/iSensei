"""Synthetic screens built from the target catalogue, to test the bench itself.

Each screen holds one candidate per target its items use (first type, first name),
laid out on a grid, plus a few distractors, and a plain grey PNG. They prove the
items, catalogue, matcher and scorer agree with each other; they say nothing about
how well any model points. Never mix them with real captures.
"""

from __future__ import annotations

import json
import struct
import zlib
from pathlib import Path
from typing import Any

from isensei_bench.load import TestSet

WIDTH, HEIGHT = 800, 480
CELL_W, CELL_H = 100, 24
DISTRACTORS = ("Status", "Ready", "Untitled")


def png(width: int, height: int, grey: int = 230) -> bytes:
    """A plain grey PNG, written by hand (no image library needed)."""
    row = b"\x00" + bytes([grey, grey, grey]) * width
    raw = zlib.compress(row * height, 9)

    def chunk(kind: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + kind
            + data
            + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
        )

    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", raw) + chunk(b"IEND", b"")


def _first_type(types: tuple[str, ...]) -> str:
    for t in types:
        if t != "Text":
            return t
    return types[0] if types else "Button"


def build_dump(ts: TestSet, app: str, state: str, ui: str) -> dict[str, Any]:
    used: list[str] = []
    for it in ts.items:
        if it.app == app and it.state == state and ui in it.ui:
            for t in it.targets:
                if t not in used:
                    used.append(t)
    cols = WIDTH // CELL_W
    cands: list[dict[str, Any]] = []

    def add(
        ctype: str, name: str, automation_id: str = "", containers: tuple[str, ...] = ()
    ) -> None:
        i = len(cands)
        x, y = (i % cols) * CELL_W, 40 + (i // cols) * (CELL_H + 6)
        c: dict[str, Any] = {
            "id": i + 1,
            "source": "uia",
            "control_type": ctype,
            "name": name,
            "rect": {"left": x, "top": y, "right": x + CELL_W - 4, "bottom": y + CELL_H},
            "enabled": True,
            "actionable": True,
            "masked": False,
            "script": "ar" if ui == "ar" else "latin",
        }
        if automation_id:
            c["automation_id"] = automation_id
        if containers:
            c["containers"] = list(containers)
        cands.append(c)

    for tid in used:
        target = ts.targets[(app, tid)]
        names = target.names.get(ui) or target.names.get("en") or ("",)
        within = target.containers.get(ui) or target.containers.get("en") or ()
        section = target.section.get(ui) or target.section.get("en") or ()
        if section:  # a panel header just before it, as on the real sidebar
            add("CheckBox", section[0].rstrip("*"))
        add(
            _first_type(target.types),
            names[0].rstrip("*"),
            target.automation_id,
            tuple(w.rstrip("*") for w in within[:1]),
        )
    for d in DISTRACTORS:
        add("Text", d)
    return {
        "schema": "isensei.see.dump/1",
        "platform": "synthetic",
        "status": "ok",
        "window": {
            "handle": 0,
            "process_id": 0,
            "process_name": "synthetic",
            "title": f"synthetic {app} {state}",
            "class_name": "",
            "rect": {"left": 0, "top": 0, "right": WIDTH, "bottom": HEIGHT},
            "scale": 1.0,
            "rtl_layout": ui == "ar",
            "minimized": False,
            "elevated_above_us": False,
        },
        "image_size": [WIDTH, HEIGHT],
        "ocr_languages": [],
        "warnings": [],
        "candidates": cands,
        "ocr_lines": [],
    }


def write_screens(ts: TestSet, out: Path) -> int:
    """Write a synthetic screen for every (app, state, UI language) the items use."""
    keys = sorted({(it.app, it.state, ui) for it in ts.items for ui in it.ui})
    image = png(WIDTH, HEIGHT)
    for app, state, ui in keys:
        d = out / app / f"{state}.{ui}"
        d.mkdir(parents=True, exist_ok=True)
        (d / "dump.json").write_text(
            json.dumps(build_dump(ts, app, state, ui), ensure_ascii=False, indent=1),
            encoding="utf-8",
        )
        (d / "image.png").write_bytes(image)
        (d / "screen.toml").write_text(
            f'app = "{app}"\nstate = "{state}"\nui = "{ui}"\nsynthetic = true\n', encoding="utf-8"
        )
    return len(keys)
