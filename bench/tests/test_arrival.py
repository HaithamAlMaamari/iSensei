"""The arrival bench with recorded replies (no network, no keys)."""

from __future__ import annotations

import json
from collections import Counter
from dataclasses import replace

import pytest
from isensei_sidecar.point.replay import ReplayBrain

from isensei_bench import arrival as ab
from isensei_bench.load import DataError, TestSet, load_testset

THERE = json.dumps({"goal": "place", "here": True, "confidence": "high"})
ON = json.dumps({"goal": "task", "here": True, "confidence": "high"})


@pytest.fixture(scope="module")
def cases() -> list[ab.FieldCase]:
    return ab.load_cases(load_testset())


def run(cases: list[ab.FieldCase], replies: list[str], cap: float = 1.0) -> ab.Run:
    brain = ReplayBrain({"picker": list(replies), "checker": list(replies)})
    return ab.run_live(brain, cases, cap)


def test_every_field_brings_up_the_question(cases: list[ab.FieldCase]) -> None:
    """The saved step must reach it on each real screen, or a paid run would ask nothing."""
    assert Counter(c.want for c in cases) == {"there": 40, "on": 80}
    ruled = [replace(c, want="there") for c in cases]
    done = run(ruled, [THERE] * len(ruled), cap=100)
    assert [o.case.id for o in done.outcomes if o.verdict != "right"] == []


def test_a_false_there_is_wrong_and_the_second_one_stops_the_run(
    cases: list[ab.FieldCase],
) -> None:
    go_on = [replace(c, want="on") for c in cases[:4]]
    done = run(go_on, [THERE, ON, THERE, ON])
    assert [o.verdict for o in done.outcomes] == ["wrong", "right", "wrong"]
    assert "too early" in done.stopped
    text = ab.report(done.outcomes, {"label": "x", "started": "", "commit": ""}, 4)
    assert "does not pass" in text


def test_a_missed_place_is_not_wrong_and_a_failed_reply_is_not_an_answer(
    cases: list[ab.FieldCase],
) -> None:
    places = [replace(c, want="there") for c in cases[:2]]
    done = run(places, [ON, "!no_credit"])
    assert [o.verdict for o in done.outcomes] == ["missed", "error"]


def test_nothing_is_asked_before_every_answer_is_ruled(cases: list[ab.FieldCase]) -> None:
    with pytest.raises(DataError):
        run([replace(cases[0], want="")], [THERE])


def test_the_entry_names_a_field_on_its_screen(synth: TestSet, tmp_path) -> None:  # type: ignore[no-untyped-def]
    path = tmp_path / "fields.toml"
    path.write_text(
        '[[field]]\nid = "a"\nscreen = "calc/main"\ntype = "Edit"\nname.en = "Nowhere"\n'
        'steps.en = ["Button Bold"]\ngoal.en = "x"\ngoal.ar = "y"\n',
        encoding="utf-8",
    )
    with pytest.raises(DataError, match="Nowhere"):
        ab.load_cases(synth, path)


def test_a_run_goes_on_without_asking_an_answer_again(cases: list[ab.FieldCase]) -> None:
    go_on = [replace(c, want="on") for c in cases[:4]]
    first = run(go_on[:3], [THERE, ON, "!no_credit"])
    had = ab.answered(first.outcomes)
    assert [o.verdict for o in had] == ["wrong", "right"]  # the failed one is asked again
    brain = ReplayBrain({"picker": [THERE, ON], "checker": [THERE, ON]})
    more = ab.run_live(brain, go_on[2:], earlier=had)
    # One false "there" before and one now: that is one too many.
    assert [o.verdict for o in more.outcomes] == ["wrong"] and "too early" in more.stopped
    assert ab.run_live(brain, go_on, earlier=[*had, *more.outcomes]).outcomes == []
