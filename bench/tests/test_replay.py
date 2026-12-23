"""Replaying a recorded run through the current WP4 logic (no model calls)."""

from __future__ import annotations

import asyncio
import json
from pathlib import Path
from typing import Any

from isensei_sidecar.point.replay import ReplayBrain

from isensei_bench.load import TestSet
from isensei_bench.pointers.replay import ReplayPointer
from isensei_bench.pointers.saved import replies_from_trace
from isensei_bench.pointers.wp4 import Wp4Pointer
from isensei_bench.run import Selection, build_cases, run_cases, write_results


def _reply(box: int | None, confidence: str = "high") -> str:
    return json.dumps({"box": box, "answer": "x", "confidence": confidence})


def _record(ts: TestSet, tmp: Path, item: str, replies: dict[str, list[str]]) -> tuple[Path, Any]:
    cases, _ = build_cases(ts, Selection(ids=(item,), uis=("en",)))
    case = cases[0]
    recs = asyncio.run(run_cases(ts, Wp4Pointer(ReplayBrain(replies)), [case]))
    path = tmp / "rec.jsonl"
    write_results(path, {"type": "run", "label": "rec", "commit": "abc"}, recs)
    return path, recs[0]


def _mark(ts: TestSet, item: str, name: str) -> int:
    cases, _ = build_cases(ts, Selection(ids=(item,), uis=("en",)))
    return int(next(c["id"] for c in cases[0].screen.candidates if c["name"] == name))


def test_replay_reproduces_the_recorded_decision(synth: TestSet, tmp_path: Path) -> None:
    item = "calc.main.en.001"
    bold, italic = _mark(synth, item, "Bold"), _mark(synth, item, "Italic")
    path, original = _record(
        synth,
        tmp_path,
        item,
        {"picker": [_reply(bold), _reply(bold)], "checker": [_reply(italic), _reply(bold)]},
    )
    assert original["decision"]["action"] == "point"
    replay = ReplayPointer(path)
    cases, _ = build_cases(synth, Selection(ids=(item,), uis=("en",)))
    again = asyncio.run(run_cases(synth, replay, cases))[0]["decision"]
    assert again["action"] == original["decision"]["action"]
    assert again["candidate_id"] == original["decision"]["candidate_id"]
    assert [s["pick"] for s in again["trace"]] == [s["pick"] for s in original["decision"]["trace"]]
    assert replay.unreplayable == []
    assert replay.describe()["replayed_from"] == "rec"


def test_replies_follow_round_order_and_keep_errors() -> None:
    trace = [
        {"round": 2, "kind": "runoff", "role": "picker", "pick": 3, "confidence": "high"},
        {"round": 1, "kind": "full", "role": "picker", "pick": 3, "confidence": "medium"},
        {"round": 1, "kind": "full", "role": "checker", "pick": None, "error": "timeout"},
    ]
    replies, order = replies_from_trace(trace)
    assert order == ["picker", "checker"]
    assert json.loads(replies["picker"][0])["confidence"] == "medium"
    assert replies["checker"] == ["!timeout"]


def test_a_round_the_recording_never_had_is_flagged(synth: TestSet, tmp_path: Path) -> None:
    item = "calc.main.en.001"
    bold, italic = _mark(synth, item, "Bold"), _mark(synth, item, "Italic")
    path, _ = _record(synth, tmp_path, item, {"picker": [_reply(bold)], "checker": [_reply(bold)]})
    # Rewrite the recording so the models disagreed: the current logic now wants a
    # second round that was never recorded.
    lines = path.read_text(encoding="utf-8").splitlines()
    rec = json.loads(lines[1])
    rec["decision"]["trace"][1]["pick"] = italic
    path.write_text(lines[0] + "\n" + json.dumps(rec) + "\n", encoding="utf-8")
    replay = ReplayPointer(path)
    cases, _ = build_cases(synth, Selection(ids=(item,), uis=("en",)))
    d = asyncio.run(run_cases(synth, replay, cases))[0]["decision"]
    assert d["action"] == "error" and "unreplayable" in d["error"]
    assert replay.unreplayable == [cases[0].id]
