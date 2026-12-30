"""The model-backed pointers, with recorded replies (no network, no keys)."""

from __future__ import annotations

import asyncio
import json
from typing import Any

from isensei_sidecar.point.replay import ReplayBrain

from isensei_bench.load import TestSet
from isensei_bench.model import Decision
from isensei_bench.pointers.baseline import BaselinePointer, build_request, parse_pick
from isensei_bench.pointers.wp4 import Wp4Pointer, to_decision
from isensei_bench.run import Selection, build_cases, run_cases
from isensei_bench.score import outcome_of


def one_case(ts: TestSet, item_id: str) -> Any:
    cases, _ = build_cases(ts, Selection(ids=(item_id,)))
    return cases[0]


def mark(case: Any, name: str) -> int:
    return int(next(c["id"] for c in case.screen.candidates if c["name"] == name))


def test_wp4_agreement_points_and_scores_right(synth: TestSet) -> None:
    case = one_case(synth, "calc.main.en.001")
    reply = json.dumps({"box": mark(case, "Bold"), "answer": "Click Bold.", "confidence": "high"})
    pointer = Wp4Pointer(ReplayBrain({"picker": [reply] * 3, "checker": [reply] * 3}))
    recs = asyncio.run(run_cases(synth, pointer, [case]))
    d = recs[0]["decision"]
    assert d["action"] == "point" and outcome_of(synth, recs[0]) == "right"
    assert {s["role"] for s in d["trace"]} == {"picker", "checker"}
    assert d["input_tokens"] > 0


def test_wp4_asks_as_the_first_question_of_a_guide(synth: TestSet) -> None:
    case = one_case(synth, "calc.main.en.001")
    reply = json.dumps({"box": None, "answer": "It can't.", "confidence": "high"})

    def last_part(guiding: bool) -> str:
        brain = ReplayBrain({"picker": [reply], "checker": [reply]})
        pointer = Wp4Pointer(brain)
        pointer.guiding = guiding
        asyncio.run(run_cases(synth, pointer, [case]))
        assert pointer.describe().get("guiding", False) is guiding
        return str(brain.requests[0][1].messages[0].parts[-1])

    assert "first step of a step-by-step guide" in last_part(True)
    assert "step-by-step guide" not in last_part(False)


def test_wp4_arabic_question_on_arabic_ui(synth: TestSet) -> None:
    cases, _ = build_cases(synth, Selection(ids=("calc.main.ar.001",), uis=("ar",)))
    case = cases[0]
    reply = json.dumps({"box": mark(case, "عريض"), "answer": "اضغط عريض.", "confidence": "high"})
    pointer = Wp4Pointer(ReplayBrain({"picker": [reply] * 3, "checker": [reply] * 3}))
    recs = asyncio.run(run_cases(synth, pointer, [case]))
    assert outcome_of(synth, recs[0]) == "right"


def test_wp4_disagreement_is_not_wrong(synth: TestSet) -> None:
    case = one_case(synth, "calc.main.en.001")
    a = json.dumps({"box": mark(case, "Bold"), "answer": "Bold.", "confidence": "high"})
    b = json.dumps({"box": mark(case, "Italic"), "answer": "Italic.", "confidence": "high"})
    pointer = Wp4Pointer(ReplayBrain({"picker": [a] * 4, "checker": [b] * 4}))
    recs = asyncio.run(run_cases(synth, pointer, [case]))
    assert recs[0]["decision"]["action"] != "point"
    assert outcome_of(synth, recs[0]) == "refused"


def test_to_decision_maps_unmarked_target_to_its_centre() -> None:
    d = to_decision(
        {
            "action": "point",
            "target": {"id": 0, "rect": {"left": 10, "top": 20, "right": 30, "bottom": 40}},
            "risk": {"risky": True, "kinds": ["delete"]},
            "rounds": [
                {"kind": "ground", "picks": [{"role": "grounder", "model": "h", "box": None}]}
            ],
            "usage": {"input_tokens": 5, "output_tokens": 2},
            "latency_ms": 7,
        }
    )
    assert d.candidate_id is None and d.point == (20.0, 30.0)
    assert d.risk == "delete" and d.latency_ms == 7 and d.trace[0]["role"] == "grounder"


def test_the_box_pointed_at_is_kept_in_the_results() -> None:
    square = {"left": 10, "top": 20, "right": 30, "bottom": 40}
    d = to_decision({"action": "point", "target": {"id": 3, "rect": square}})
    saved = Decision.from_json(json.loads(json.dumps(d.to_json())))
    assert saved.candidate_id == 3 and saved.rect == square


def test_baseline_request_has_image_and_marks(synth: TestSet) -> None:
    case = one_case(synth, "calc.main.en.001")
    req = build_request(case)
    parts = req.messages[0].parts
    assert len(parts) == 2 and "#1 [" in getattr(parts[1], "text", "")
    assert req.json_schema is not None


def test_baseline_parse_pick() -> None:
    assert parse_pick('```json\n{"mark": "#4", "risk": "delete", "answer": "x"}\n```') == (
        4,
        "delete",
        "x",
    )
    assert parse_pick('{"mark": null, "risk": null, "answer": "no"}') == (None, None, "no")


class _Cfg:
    def __init__(self, roles: list[str]) -> None:
        self.roles = {r: type("R", (), {"model": f"m-{r}"})() for r in roles}


class _Brain:
    def __init__(self, replies: dict[str, str]) -> None:
        self.config = _Cfg(list(replies))
        self._replies = replies

    async def ask_roles(self, roles: list[str], request: Any) -> list[Any]:
        from isensei_sidecar.brain.adapter import RoleOutcome
        from isensei_sidecar.brain.types import ChatResult

        return [RoleOutcome(r, result=ChatResult(self._replies[r], "p", "m")) for r in roles]


def test_baseline_points_only_when_all_roles_agree(synth: TestSet) -> None:
    case = one_case(synth, "calc.main.en.001")
    bold, italic = mark(case, "Bold"), mark(case, "Italic")
    agree = BaselinePointer(
        _Brain(
            {
                "a": json.dumps({"mark": bold, "risk": None, "answer": "x"}),  # type: ignore[arg-type]
                "b": json.dumps({"mark": bold, "risk": None, "answer": "y"}),
            }
        ),
        ["a", "b"],
    )
    split = BaselinePointer(
        _Brain(
            {
                "a": json.dumps({"mark": bold, "risk": None, "answer": "x"}),  # type: ignore[arg-type]
                "b": json.dumps({"mark": italic, "risk": None, "answer": "y"}),
            }
        ),
        ["a", "b"],
    )
    d1 = asyncio.run(agree.decide(case))
    d2 = asyncio.run(split.decide(case))
    assert d1.action == "point" and d1.candidate_id == bold
    assert d2.action == "not_sure" and len(d2.trace) == 2


def test_a_capped_run_stops_asking_and_keeps_every_paid_answer(synth: TestSet) -> None:
    ids = ("calc.main.en.001", "calc.main.en.002", "calc.main.en.003")
    cases, _ = build_cases(synth, Selection(ids=ids))
    reply = json.dumps({"box": mark(cases[0], "Bold"), "answer": "Bold.", "confidence": "high"})
    pointer = Wp4Pointer(ReplayBrain({"picker": [reply] * 9, "checker": [reply] * 9}))
    kept: list[dict[str, Any]] = []
    recs = asyncio.run(
        run_cases(synth, pointer, cases, stop=lambda: pointer.spent > 0, sink=kept.append)
    )
    assert pointer.spent > 0
    assert [r["item"] for r in recs] == ["calc.main.en.001"]
    assert kept == recs
