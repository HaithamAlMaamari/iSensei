"""Offline (or live) accuracy run over a folder of pointing cases.

    uv run python -m isensei_sidecar.point.eval CASES_DIR [--live] [--no-checker]

One JSON file per case:

    {"id": "calc-bold-en", "language": "en", "question": "...",
     "snapshot": {"status": "ok", "window": {"rect": {...}}, "candidates": [...],
                  "image": {"png_file": "calc-bold-en.png"}},
     "expected": {"name": "Bold", "control_type": "Button"} | {"id": 7} | null,
     "expected_any": [ ...more acceptable controls, optional... ],
     "replies": {"picker": ["{...}", ...], "checker": [...]}}

``expected: null`` means the right answer is not on screen, so any point is wrong.
Without ``--live``, recorded ``replies`` are played back. With ``--live``, the real
models from your models config are asked (needs keys; costs a few cents per case).

The official score comes from the test bench (``bench/``); this is the quick check
for the pointing logic itself. A refusal (none, not sure, cannot see) is never wrong.
"""

from __future__ import annotations

import argparse
import asyncio
import base64
import json
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any

from isensei_sidecar.point.decide import Asker, decide
from isensei_sidecar.point.replay import ReplayBrain
from isensei_sidecar.point.types import Decision, PointRequest, PointSettings

PASS_RIGHT = 0.90
PASS_WRONG = 0.02


def _norm(text: str) -> str:
    return " ".join(text.replace("&", "").replace("…", "").split()).casefold()


def outcome(
    decision: Decision, expected: dict[str, Any] | None, expected_any: list[Any] | None = None
) -> str:
    """right, wrong or refused. ``expected_any`` lists every acceptable control."""
    accepted = [e for e in (expected_any or []) if isinstance(e, dict)]
    if expected is not None and expected not in accepted:
        accepted.insert(0, expected)
    if decision.action != "point" or decision.target is None:
        return "right" if not accepted else "refused"
    if not accepted:
        return "wrong"
    results = [_match(decision, e) for e in accepted]
    return "right" if "right" in results else "wrong"


def _match(decision: Decision, expected: dict[str, Any]) -> str:
    assert decision.target is not None  # noqa: S101 - caller checks
    t = decision.target
    if "id" in expected:
        return "right" if t.id == expected["id"] else "wrong"
    if _norm(t.name) != _norm(str(expected.get("name", ""))):
        return "wrong"
    ctype = expected.get("control_type")
    return "right" if not ctype or ctype == t.control_type else "wrong"


def load_case(path: Path) -> dict[str, Any]:
    case: dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))
    image = case.get("snapshot", {}).get("image")
    if isinstance(image, dict) and "png_file" in image:
        png = (path.parent / image["png_file"]).read_bytes()
        case["snapshot"]["image"] = {"png": base64.b64encode(png).decode("ascii")}
    return case


async def run(cases: list[dict[str, Any]], live: Asker | None, settings: dict[str, Any]) -> int:
    tally: dict[str, dict[str, int]] = defaultdict(lambda: defaultdict(int))
    for case in cases:
        req = PointRequest.from_json(
            {
                "question": case["question"],
                "language": case.get("language"),
                "snapshot": case["snapshot"],
                "settings": settings or None,
            }
        )
        brain: Asker = live if live is not None else ReplayBrain(case.get("replies", {}))
        d = await decide(brain, req)
        result = outcome(d, case.get("expected"), case.get("expected_any"))
        lang = case.get("language") or d.language
        tally[lang][result] += 1
        tally[lang]["n"] += 1
        target = f"#{d.target.id} {d.target.name}" if d.target else "-"
        print(f"{result:8} {d.action:10} {d.reason:28} {target:30} {case.get('id', '?')}")

    ok = True
    print()
    print("lang   n   right  wrong  refused  pass")
    for lang in sorted(tally):
        t = tally[lang]
        n = t["n"]
        right, wrong = t["right"] / n, t["wrong"] / n
        passed = right >= PASS_RIGHT and wrong < PASS_WRONG
        ok = ok and passed
        print(
            f"{lang:4} {n:3} {right:7.1%} {wrong:6.1%} {t['refused'] / n:8.1%}  "
            f"{'yes' if passed else 'NO'}"
        )
    return 0 if ok else 1


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(prog="python -m isensei_sidecar.point.eval")
    ap.add_argument("cases", type=Path, help="folder of case .json files")
    ap.add_argument("--live", action="store_true", help="ask the real models (needs keys)")
    ap.add_argument("--config", type=Path, help="models config to use with --live")
    ap.add_argument("--no-checker", action="store_true", help="picker alone (single-model rule)")
    args = ap.parse_args(argv)
    files = sorted(args.cases.glob("*.json"))
    if not files:
        print(f"no .json cases in {args.cases}", file=sys.stderr)
        return 2
    live: Asker | None = None
    if args.live:
        from isensei_sidecar.brain import Brain, load_config
        from isensei_sidecar.keys import KeyringStore

        live = Brain(load_config(args.config), KeyringStore())
    settings: dict[str, Any] = {"checker": None} if args.no_checker else {}
    PointSettings.from_json(settings or None)
    return asyncio.run(run([load_case(f) for f in files], live, settings))


if __name__ == "__main__":
    raise SystemExit(main())
