"""Only the quick checker is asked live; the rest comes from saved runs (no real calls)."""

from __future__ import annotations

import asyncio
import json
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest
from isensei_sidecar.brain.config import builtin_config
from isensei_sidecar.point.replay import ReplayBrain

from isensei_bench.load import TestSet
from isensei_bench.model import Case
from isensei_bench.pointers.saved import SavedRuns
from isensei_bench.pointers.wp4 import Wp4Pointer
from isensei_bench.run import Selection, build_cases, run_cases, write_results

ITEM = "calc.main.en.001"


class LiveBrain(ReplayBrain):
    """The product's own roles, so the checker can think less."""

    @property
    def config(self) -> Any:
        return SimpleNamespace(roles=builtin_config().roles, source="test")


def _reply(box: int | None, confidence: str = "high") -> str:
    return json.dumps({"box": box, "answer": "x", "confidence": confidence})


@pytest.fixture
def case(synth: TestSet) -> Case:
    return build_cases(synth, Selection(ids=(ITEM,), uis=("en",)))[0][0]


def _mark(case: Case, name: str) -> int:
    return int(next(c["id"] for c in case.screen.candidates if c["name"] == name))


def _saved(ts: TestSet, tmp: Path, case: Case, picker: list[str], checker: list[str]) -> Path:
    before = Wp4Pointer(ReplayBrain({"picker": picker, "checker": checker}))
    path = tmp / "saved.jsonl"
    records = asyncio.run(run_cases(ts, before, [case]))
    write_results(path, {"type": "run", "label": "saved", "commit": "abc"}, records)
    return path


def _again(ts: TestSet, path: Path, case: Case, *quick: str) -> tuple[Any, LiveBrain]:
    live = LiveBrain({"checker": quick})
    pointer = Wp4Pointer(live, saved=SavedRuns([path]))
    return asyncio.run(run_cases(ts, pointer, [case]))[0]["decision"], live


def test_a_quick_answer_that_agrees_settles_it(synth: TestSet, tmp_path: Path, case: Case) -> None:
    bold, italic = _mark(case, "Bold"), _mark(case, "Italic")
    path = _saved(synth, tmp_path, case, [_reply(bold)] * 2, [_reply(italic)] * 2)
    d, live = _again(synth, path, case, _reply(bold))
    assert (d["action"], d["candidate_id"]) == ("point", bold)
    assert [(roles, r.light) for roles, r in live.requests] == [(("checker",), ("checker",))]


def test_a_quick_answer_that_disagrees_gives_the_saved_result(
    synth: TestSet, tmp_path: Path, case: Case
) -> None:
    bold, italic = _mark(case, "Bold"), _mark(case, "Italic")
    path = _saved(synth, tmp_path, case, [_reply(bold)] * 2, [_reply(italic), _reply(bold)])
    d, live = _again(synth, path, case, _reply(None))
    assert (d["action"], d["candidate_id"]) == ("point", bold)
    assert [s["pick"] for s in d["trace"]] == [bold, None, italic, bold, bold]
    assert len(live.requests) == 1  # nothing else was paid for


def test_a_saved_answer_for_another_screen_does_not_count(
    synth: TestSet, tmp_path: Path, case: Case
) -> None:
    bold = _mark(case, "Bold")
    path = _saved(synth, tmp_path, case, [_reply(bold)], [_reply(bold)])
    path.write_text(path.read_text().replace('"screen_digest": "', '"screen_digest": "x'))
    assert SavedRuns([path]).decision(case) is None


def test_the_last_answer_that_fits_the_screen_and_the_words_counts(
    synth: TestSet, tmp_path: Path, case: Case
) -> None:
    bold, italic = _mark(case, "Bold"), _mark(case, "Italic")
    old = _saved(synth, tmp_path, case, [_reply(bold)], [_reply(bold)]).rename(tmp_path / "a")
    new = _saved(synth, tmp_path, case, [_reply(italic)], [_reply(italic)]).rename(tmp_path / "b")

    def pick(*paths: Path) -> Any:
        decision = SavedRuns(paths).decision(case)
        return decision and decision["candidate_id"]

    assert pick(old, new) == italic
    head, line = new.read_text().splitlines()
    other_words = json.dumps(json.loads(line) | {"question": "Something else?"})
    new.write_text(f"{head}\n{other_words}\n")
    assert pick(old, new) == bold
    assert pick(new) is None


def test_the_time_of_every_live_call_is_kept(synth: TestSet, tmp_path: Path, case: Case) -> None:
    bold = _mark(case, "Bold")
    path = _saved(synth, tmp_path, case, [_reply(bold)], [_reply(bold)])
    d, _ = _again(synth, path, case, _reply(bold))
    assert {s["role"]: s["ms"] for s in d["trace"]} == {"picker": 0, "checker": 100}


def test_only_a_saved_disagreement_can_change(synth: TestSet, tmp_path: Path, case: Case) -> None:
    bold, italic = _mark(case, "Bold"), _mark(case, "Italic")
    differ = _saved(synth, tmp_path, case, [_reply(bold)] * 2, [_reply(italic), _reply(bold)])
    assert SavedRuns([differ]).disagreed(case)
    same = _saved(synth, tmp_path, case, [_reply(bold)], [_reply(bold)])
    assert not SavedRuns([same]).disagreed(case)
