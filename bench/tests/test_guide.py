"""The guide bench on synthetic screens, with recorded replies (no network, no keys)."""

from __future__ import annotations

import json
from collections import Counter
from dataclasses import replace
from pathlib import Path

import pytest
from isensei_sidecar.point.replay import ReplayBrain

from isensei_bench import guide as gb
from isensei_bench.load import DATA_DIR, DataError, TestSet
from isensei_bench.match import resolve, screen_digest

TASK = """
[[task]]
id = "bold_then_italic"
app = "calc"
goal.en = "Make this cell bold and italic"
goal.ar = "اجعل هذه الخلية بخط عريض ومائل"
ui = ["en"]
steps = [
  { state = "main", target = "bold" },
  { state = "main", target = "italic" },
]
end = "main"
"""


@pytest.fixture
def tasks(tmp_path: Path) -> list[gb.Task]:
    path = tmp_path / "tasks.toml"
    path.write_text(TASK, encoding="utf-8")
    return gb.load_tasks(path)


def reply(ts: TestSet, target: str | None, done: bool = False) -> str:
    screen = ts.screens[("calc", "main", "en")]
    box = resolve(ts.target("calc", target), screen)[0] if target else None
    return json.dumps(
        {"box": box, "answer": "Next.", "confidence": "high", "done": done, "step_in_words": False}
    )


def run(ts: TestSet, tasks: list[gb.Task], replies: list[str], **stops: float) -> gb.Run:
    brain = ReplayBrain({"picker": list(replies), "checker": list(replies)})
    return gb.run_live(brain, ts, gb.cases_of(ts, tasks, ("en",)), **stops)  # type: ignore[arg-type]


def test_each_step_is_asked_with_the_steps_before_it(synth: TestSet, tasks: list[gb.Task]) -> None:
    assert gb.check(synth, tasks) == [] and gb.missing(synth, tasks) == []
    first, second, last = (gb.request_json(synth, c) for c in gb.cases_of(synth, tasks, ("en",)))
    assert "guide" not in first
    assert second["guide"]["steps"] == [{"name": "Bold", "control_type": "Button", "typed": False}]
    assert [s["name"] for s in last["guide"]["steps"]] == ["Bold", "Italic"]


def test_a_task_is_finished_when_every_answer_is_right(
    synth: TestSet, tasks: list[gb.Task]
) -> None:
    good = [reply(synth, "bold"), reply(synth, "italic"), reply(synth, None, done=True)]
    got = run(synth, tasks, good)
    assert [o.verdict for o in got.outcomes] == ["right"] * 3
    assert "| en | all | 3 | 3/3 (100.0%) | 0/3 (0.0%) | 0 | 1/1 (100.0%) | yes |" in gb.report(
        got.outcomes, [], gb.cases_of(synth, tasks, ("en",))
    )


def test_a_false_done_and_a_wrong_control_are_wrong(synth: TestSet, tasks: list[gb.Task]) -> None:
    early = reply(synth, None, done=True)
    got = run(synth, tasks, [early, early, reply(synth, "bold")])
    # On the first question there is no guide yet, so nothing can be done.
    assert [o.verdict for o in got.outcomes] == ["refused", "wrong", "wrong"]
    assert "0/1 (0.0%)" in gb.report(got.outcomes, [], [])


def test_a_part_of_the_test_never_passes(synth: TestSet, tasks: list[gb.Task]) -> None:
    good = [reply(synth, "bold"), reply(synth, "italic"), reply(synth, None, done=True)]
    got = run(synth, tasks, good)
    whole = gb.cases_of(synth, tasks)
    assert "| yes |" in gb.report(got.outcomes, [], whole)  # Arabic is reported on its own
    assert "not finished, 1 left" in gb.report(got.outcomes[:2], [], whole)


def test_another_fair_control_is_right(synth: TestSet, tasks: list[gb.Task]) -> None:
    fair = replace(tasks[0], steps=(gb.Step("main", "bold", also=("italic",)), tasks[0].steps[1]))
    assert gb.check(synth, [fair]) == []
    got = run(synth, [fair], [reply(synth, "italic")] * 2 + [reply(synth, None, done=True)])
    assert [o.verdict for o in got.outcomes] == ["right"] * 3


def test_a_fair_control_on_the_last_screen(synth: TestSet, tasks: list[gb.Task]) -> None:
    steps = [reply(synth, "bold"), reply(synth, "italic")]
    fair = replace(tasks[0], end_also=("bold",))
    assert gb.check(synth, [fair]) == []
    assert run(synth, [fair], [*steps, reply(synth, "bold")]).outcomes[-1].verdict == "right"
    # Other controls there stay wrong.
    got = run(synth, [fair], [*steps, reply(synth, "italic")])
    assert got.outcomes[-1].verdict == "wrong" and got.outcomes[-1].reviewed is None
    assert gb.check(synth, [replace(fair, end_also=("no_such",))]) == [
        "bold_then_italic: end: unknown target no_such"
    ]


def test_a_later_review_is_shown_beside_the_main_score(
    synth: TestSet, tasks: list[gb.Task]
) -> None:
    late = replace(tasks[0], end_also=("bold",), end_reviewed=True)
    steps = [reply(synth, "bold"), reply(synth, "italic")]
    got = run(synth, [late], [*steps, reply(synth, "bold")])
    last = got.outcomes[-1]
    assert (last.verdict, last.reviewed) == ("wrong", "right")
    md = gb.report(got.outcomes, [], gb.cases_of(synth, [late], ("en",)))
    assert "| en | all | 3 | 2/3 (66.7%) | 1/3 (33.3%) |" in md
    assert "- en, all: 3/3 (100.0%) right, 0/3 (0.0%) wrong" in md
    assert "en, last screens alone: 0 right, 1 wrong of 1." in md


def test_the_checker_alone_can_be_asked_again(synth: TestSet, tasks: list[gb.Task]) -> None:
    good = [reply(synth, "bold"), reply(synth, "italic"), reply(synth, None, done=True)]
    first = run(synth, tasks, good)
    saved = {o.case.id: o.decision for o in first.outcomes if o.case.at > 0}
    cases = [c for c in gb.cases_of(synth, tasks, ("en",)) if c.id in saved]
    live = ReplayBrain({"picker": [], "checker": [good[1], good[1]]})
    again = gb.run_live(gb.SavedPicker(live, saved), synth, cases)
    both = gb.latest([*first.outcomes, *again.outcomes])
    assert [o.verdict for o in both] == ["right", "right", "refused"]
    # The checker no longer says it is finished: not both, so not done.
    assert [o.verdict for o in again.outcomes] == ["right", "refused"]
    assert live.calls("picker") == 0 and live.calls("checker") == 2


def test_only_the_question_at_a_new_field_is_asked_again(
    synth: TestSet, tasks: list[gb.Task]
) -> None:
    screen = synth.screens[("calc", "main", "en")]
    field = next(c for c in screen.candidates if c["control_type"] in ("Edit", "ComboBox"))
    point = {"box": field["id"], "answer": "Next.", "confidence": "high", "done": False}
    # The product asks about the field from the second question on.
    first = run(synth, tasks, [json.dumps(point)] * 5)
    assert [gb.at_new_field(synth, o.case, o.decision) for o in first.outcomes] == [
        False,
        True,
        True,
    ]
    saved = {o.case.id: {**o.decision, "rounds": o.decision["rounds"][:1]} for o in first.outcomes}
    there = json.dumps({"goal": "place", "here": True, "confidence": "high"})
    # "You're there" is right only at a field of the form the task ends at.
    form = next(
        t
        for (app, t), target in synth.targets.items()
        if app == "calc" and field["id"] in resolve(target, screen)
    )
    ends = [
        tasks[0],
        replace(tasks[0], end_fields=("bold",)),
        replace(tasks[0], end_fields=(form,)),
    ]
    last = [c for c in gb.cases_of(synth, ends, ("en",)) if c.last]
    assert gb.check(synth, ends[2:]) == []
    live = ReplayBrain({"picker": [there] * 3, "checker": [there] * 3})
    again = gb.run_live(gb.SavedRounds(live, saved), synth, last)
    assert [o.verdict for o in again.outcomes] == ["wrong", "wrong", "right"]
    assert "Asked whether the person was there: 3" in gb.report(again.outcomes, [], last)
    assert live.calls("picker") == live.calls("checker") == 3


def test_the_run_stops_at_the_wrong_limit_and_the_cap(synth: TestSet, tasks: list[gb.Task]) -> None:
    got = run(synth, tasks, [reply(synth, "italic")] * 3, max_wrong=1)
    assert len(got.outcomes) == 1 and got.stopped == "1 wrong answers in en"
    assert run(synth, tasks, [], cap=0.01).outcomes == []


def test_a_saved_run_is_scored_again(synth: TestSet, tasks: list[gb.Task], tmp_path: Path) -> None:
    got = run(synth, tasks, [reply(synth, "bold")] * 3)
    path = tmp_path / "run.jsonl"
    lines = [gb.header("x", {}, 1.0, 9), *(o.to_json() for o in got.outcomes)]
    path.write_text("\n".join(json.dumps(x) for x in lines) + '\n{"type": "ca', encoding="utf-8")
    head, again = gb.read_results(path, synth, tasks)
    assert head["label"] == "x"
    assert [o.verdict for o in again] == [o.verdict for o in got.outcomes]


def test_bad_tasks_are_found(synth: TestSet, tasks: list[gb.Task], tmp_path: Path) -> None:
    path = tmp_path / "bad.toml"
    bad = TASK.replace('"italic"', '"no_such"').replace('end = "main"', 'end = "x"')
    path.write_text(bad, encoding="utf-8")
    problems = gb.check(synth, gb.load_tasks(path))
    assert any("no_such" in p for p in problems) and any("calc/x" in p for p in problems)
    path.write_text(TASK.replace("goal.ar", "goal.fr"), encoding="utf-8")
    with pytest.raises(DataError):
        gb.load_tasks(path)


def test_the_step_after_typing_is_asked_on_the_screen_before_it(real: TestSet) -> None:
    (task,) = [t for t in gb.load_tasks() if t.id == "writer_bottom_margin"]
    cases = [c for c in gb.cases_of(real, [task], ("en",)) if c.ui == "en"]
    (after,) = gb.typed_only(real, cases)
    assert task.steps[after.at - 1].typed and not after.last
    before, now = (gb.screen_of(real, replace(after, at=n)) for n in (after.at - 1, after.at))
    ok = resolve(real.target("writer", task.steps[after.at].target), before)[0]
    says = {"box": ok, "answer": "Press OK.", "confidence": "high", "done": False}
    for typed, verdict in (("2 cm", "refused"), ("1 cm", "right")):
        text = json.dumps(says | {"typed": typed})
        brain = ReplayBrain({"picker": [text], "checker": [text]})
        (o,) = gb.run_live(brain, real, [after], ahead=True).outcomes
        assert o.verdict == verdict, o.why
    assert o.digest == screen_digest(now)
    said = str(brain.requests[0][1].messages[0].parts[-1])
    assert "is typing in that field now" in said


def test_the_real_tasks_are_complete(real: TestSet) -> None:
    tasks = gb.load_tasks()
    assert gb.check(real, tasks) == []
    assert Counter(t.app == "chrome" for t in tasks) == {True: 32, False: 28}
    # Decided after answers had been seen, so it must stay out of the main score.
    assert {t.id for t in tasks if t.end_reviewed} == {"mdn_properties"}
    # Every made-up screen a task needs exists on the sample page.
    page = (DATA_DIR / "sample" / "guide-sites.html").read_text(encoding="utf-8")
    for t in tasks:
        if t.id.split("_")[0] in ("clinic", "library", "store", "board", "school", "parcel"):
            assert [s for s in t.states if f"{s}: () =>" not in page] == []


def test_a_screen_the_pressed_control_does_not_open_is_found(real: TestSet) -> None:
    tasks = {t.id: t for t in gb.load_tasks()}
    for tid, button in (("calc_currency_open", "fmt_currency"), ("writer_table_open", "w_table")):
        task = tasks[tid]
        wrong = replace(task, steps=(replace(task.steps[0], target=button), *task.steps[1:]))
        assert [p for p in gb.check(real, [wrong]) if "doesn't open" in p]


def test_each_office_screen_says_what_opens_it(real: TestSet) -> None:
    for t in gb.load_tasks():
        if t.app in ("calc", "writer"):
            assert all(real.states[(t.app, s)].opened_by for s in t.states[1:]), t.id
