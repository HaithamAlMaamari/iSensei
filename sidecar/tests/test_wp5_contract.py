"""The contract between the core's question loop (WP5) and `point.ask`.

`src-tauri/src/ask/fixtures/request.json` is exactly what the Rust core sends for a
fake window, and `scenarios.json` holds recorded model replies plus the decision the
core expects back. The Rust tests (`src-tauri/src/ask/tests.rs`) check the same files
from their side, so a change on either side that breaks the other fails CI.
"""

from __future__ import annotations

import asyncio
import json
from pathlib import Path
from typing import Any

import pytest

from isensei_sidecar.point import PointRequest, decide
from isensei_sidecar.point.replay import ReplayBrain

FIXTURES = Path(__file__).resolve().parents[2] / "src-tauri" / "src" / "ask" / "fixtures"
REQUEST: dict[str, Any] = json.loads((FIXTURES / "request.json").read_text(encoding="utf-8"))
SCENARIOS: list[dict[str, Any]] = json.loads(
    (FIXTURES / "scenarios.json").read_text(encoding="utf-8")
)


def test_core_request_parses() -> None:
    req = PointRequest.from_json(dict(REQUEST, question="Where is Bold?"))
    assert req.snapshot.status == "ok"
    assert [c.name for c in req.snapshot.candidates] == ["Sum", "Bold", "Font Name"]
    assert req.snapshot.image is not None
    assert req.snapshot.controls


@pytest.mark.parametrize("scenario", SCENARIOS, ids=[s["name"] for s in SCENARIOS])
def test_recorded_scenario_gives_the_decision_the_core_expects(scenario: dict[str, Any]) -> None:
    req = PointRequest.from_json(dict(REQUEST, question=scenario["question"]))
    got = asyncio.run(decide(ReplayBrain(scenario["replies"]), req)).to_json()
    assert got == scenario["decision"]
