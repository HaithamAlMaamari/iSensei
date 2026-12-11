"""Export cases in the shape WP4's own eval CLI reads (one JSON per case)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from isensei_bench.load import TestSet
from isensei_bench.match import resolve
from isensei_bench.model import Case


def expected_controls(ts: TestSet, case: Case) -> list[dict[str, Any]]:
    out = []
    for tid in case.item.targets:
        t = ts.target(case.item.app, tid)
        for cid in resolve(t, case.screen):
            c = case.screen.candidate(cid) or {}
            out.append(
                {
                    "target": tid,
                    "id": cid,
                    "name": c.get("name"),
                    "control_type": c.get("control_type"),
                }
            )
    return out


def export_wp4(ts: TestSet, cases: list[Case], out: Path) -> int:
    out.mkdir(parents=True, exist_ok=True)
    (out / "screens").mkdir(exist_ok=True)
    n = 0
    for case in cases:
        s = case.screen
        png_name = None
        if s.image_png:
            png_name = f"screens/{s.app}-{s.state}-{s.ui}.png"
            p = out / png_name
            if not p.exists():
                p.write_bytes(s.image_png)
        window = s.dump.get("window") or {}
        snapshot: dict[str, Any] = {
            "status": s.dump.get("status", "ok"),
            "window": {"rect": window.get("rect"), "rtl_layout": bool(window.get("rtl_layout"))},
            "candidates": s.candidates,
        }
        if png_name:
            snapshot["image"] = {"png_file": png_name}
        accepted = expected_controls(ts, case)
        if case.item.targets and not accepted:
            continue  # broken item: nothing to expect
        first = accepted[0] if accepted else None
        obj = {
            "id": case.id,
            "app": case.item.app,
            "language": case.item.lang,
            "ui_language": s.ui,
            "kind": case.item.kind,
            "question": case.item.question,
            "snapshot": snapshot,
            "expected": {"name": first["name"], "control_type": first["control_type"]}
            if first
            else None,
            "expected_any": accepted,
            "risk": case.item.risk,
        }
        (out / f"{case.id}.json").write_text(
            json.dumps(obj, ensure_ascii=False, indent=1), encoding="utf-8", newline="\n"
        )
        n += 1
    return n
