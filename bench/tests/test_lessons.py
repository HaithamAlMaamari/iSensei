"""Recorded lessons on the captured Calc and Writer screens.

The lessons under ``pointing/lessons/`` are written the way the recorder writes them
(no pictures). ``pointing/lessons/cases.toml`` says, for each lesson and screen, what
iSensei should point at or that it should not point. These tests run the free part
(no models): the app check, the step finder and the exact-match shortcut.
"""

from __future__ import annotations

import asyncio
import json
from pathlib import Path

import pytest
from isensei_sidecar.brain.types import TextPart
from isensei_sidecar.lessons import Lesson, load_lesson
from isensei_sidecar.lessons.match import current_step, needs_step_question, step_request
from isensei_sidecar.point.replay import ReplayBrain
from isensei_sidecar.point.types import Candidate

from isensei_bench import lessons as lb
from isensei_bench.load import DataError, TestSet

LESSONS = lb.LESSONS_DIR


@pytest.fixture(scope="module")
def lessons() -> dict[str, Lesson]:
    return lb.load_lessons()


@pytest.fixture(scope="module")
def cases() -> list[lb.LessonCase]:
    return lb.load_cases()


def _case(cases: list[lb.LessonCase], lesson: str, screen: str) -> lb.LessonCase:
    return next(c for c in cases if c.lesson == lesson and c.screen == screen and not c.after)


def test_all_bench_lessons_load(lessons: dict[str, Lesson]) -> None:
    folders = sorted(p.parent for p in LESSONS.glob("*/*/lesson.toml"))
    assert len(folders) == len(lessons) >= 3
    for folder in folders:
        assert load_lesson(folder).id == folder.name


def test_cases_cover_every_screen_of_each_lesson_app(
    real: TestSet, lessons: dict[str, Lesson], cases: list[lb.LessonCase]
) -> None:
    assert {c.lesson for c in cases} == set(lessons)
    # Screens without questions belong to the step-by-step guide tasks.
    # So does the open size grid of Writer's Table button, which has questions of its own.
    asked = {(i.app, i.state) for i in real.items} - {("writer", "table_grid")}
    for lid, lesson in lessons.items():
        app = next(c.screen.split("/")[0] for c in cases if c.lesson == lid)
        screens = {f"{a}/{s}.{u}" for (a, s, u) in real.screens if a == app and (a, s) in asked}
        if lesson.ui_language == "ar":
            screens = {x for x in screens if x.endswith(".ar")}
        covered = {c.screen for c in cases if c.lesson == lid}
        assert screens <= covered, (lid, sorted(screens - covered))
    # Enough cases that should point, in each question language, to judge the 90% bar.
    for lang in ("en", "ar"):
        assert sum(1 for c in cases if c.lang == lang and c.expect is not None) >= 80


def test_step_proposed_to_the_models(
    real: TestSet, lessons: dict[str, Lesson], cases: list[lb.LessonCase]
) -> None:
    """The free half of the product path: the right step is proposed for every case that
    should point, except where the app's UI is in another language than the lesson (no
    control name matches, so it starts from step 1: a known limit)."""
    for c in cases:
        if c.expect is None or c.kind in ("other_language", "stale"):
            continue
        idx, _ = lb._proposal(lessons[c.lesson], lb.screen_of(real, c), c)
        assert idx + 1 == c.step, c.id


def test_lessons_never_reach_another_app(
    real: TestSet, lessons: dict[str, Lesson], cases: list[lb.LessonCase]
) -> None:
    for c in cases:
        if c.kind == "wrong_app":
            assert not lb.reaches_lesson(lessons[c.lesson], lb.screen_of(real, c)), c.id


def test_exact_shortcut_is_wrong_only_where_the_models_are_needed(
    real: TestSet, lessons: dict[str, Lesson], cases: list[lb.LessonCase]
) -> None:
    """With the shortcut on, every right-state case points right, but a modal dialog in
    front of the step's control and a stale lesson make it point wrong. That is why it is
    off in the product and both models judge each step."""
    outcomes = [lb.local_outcome(real, lessons, c) for c in cases]
    wrong_kinds = {o.case.kind for o in outcomes if o.verdict == "wrong"}
    assert wrong_kinds <= {"wrong_state", "stale"}
    for o in outcomes:
        if o.case.kind in ("right_state", "after_pointing"):
            assert o.verdict == "right", o.case.id


@pytest.mark.parametrize(
    ("lesson", "screen"),
    [
        # Format Cells open on the wrong tab: not OK, the step still to do.
        ("calc-decimal-places", "calc/fc_alignment.en"),
        ("calc-decimal-places", "calc/fc_borders.en"),
        ("calc-decimal-places-ar", "calc/fc_alignment.ar"),
        ("calc-decimal-places-ar", "calc/fc_borders.ar"),
        # Another dialog with an OK button.
        ("calc-decimal-places", "calc/sort.en"),
        ("calc-sort-descending", "calc/fc_numbers.en"),
        # Writer shares Calc's process.
        ("calc-decimal-places", "writer/main.en"),
        ("calc-decimal-places-ar", "writer/main.ar"),
        ("calc-decimal-places", "writer/paragraph.en"),
    ],
)
def test_wrong_state_and_wrong_app_never_point(
    real: TestSet,
    lessons: dict[str, Lesson],
    cases: list[lb.LessonCase],
    lesson: str,
    screen: str,
) -> None:
    case = _case(cases, lesson, screen)
    assert case.expect is None
    try:
        out = lb.local_outcome(real, lessons, case)
    except DataError:
        pytest.skip(f"{screen} is not captured")
    assert out.pointed is None


def _cands(real: TestSet, app: str, state: str, ui: str) -> tuple[Candidate, ...]:
    screen = real.screens.get((app, state, ui))
    if screen is None:
        pytest.skip(f"{app}/{state}.{ui} is not captured")
    return tuple(Candidate.from_json(c) for c in screen.candidates)


def test_wrong_tab_proposes_the_step_still_to_do(real: TestSet, lessons: dict[str, Lesson]) -> None:
    cands = _cands(real, "calc", "fc_alignment", "en")
    at, found = current_step(lessons["calc-decimal-places"], cands, None)
    assert at == 2 and found[2].found == "absent"  # "Set Decimal places", not "Click OK"


def test_after_pointing_an_always_there_ok_does_not_skip_ahead(
    real: TestSet, lessons: dict[str, Lesson]
) -> None:
    # Just pointed at Descending: OK is on screen, but it was on screen all along, so
    # the person stays on Descending until something proves they moved on.
    cands = _cands(real, "calc", "sort", "en")
    assert current_step(lessons["calc-sort-descending"], cands, 2)[0] == 2


def test_live_path_runs_on_recorded_replies(
    real: TestSet, lessons: dict[str, Lesson], cases: list[lb.LessonCase]
) -> None:
    """The live bench drives the product's ``Lessons.answer``: here with recorded
    replies, both models agreeing on the spinner."""
    case = _case(cases, "calc-decimal-places", "calc/fc_numbers.en")
    try:
        lb.screen_of(real, case)
    except DataError:
        pytest.skip("calc/fc_numbers.en is not captured")
    pick = json.dumps({"lesson": "calc-decimal-places", "confidence": "high"})
    point = json.dumps(
        {
            "box": 42,
            "answer": "Set it to 2.",
            "risk": [],
            "confidence": "high",
            "unmarked_visible": False,
            "also_ok": [],
        }
    )
    brain = ReplayBrain({"picker": [pick, point], "checker": [pick, point]})
    out = asyncio.run(lb.live_outcome(brain, real, lessons, case))
    assert out.pointed == 42 and out.verdict == "right" and out.step == 3
    first = brain.requests[0][1].messages[0].parts[0]
    assert "App in front: LibreOffice Calc" in getattr(first, "text", "")


def test_live_run_stops_once_too_many_points_are_wrong(
    real: TestSet, lessons: dict[str, Lesson], cases: list[lb.LessonCase]
) -> None:
    picked = [
        c
        for c in cases
        if c.lesson == "paint-bold-text" and c.screen == "paint/resize.en" and not c.after
    ]
    if len(picked) < 2:
        pytest.skip("paint/resize.en is not captured")
    pick = json.dumps({"lesson": "paint-bold-text", "confidence": "high"})
    point = json.dumps(
        {
            "box": 19,
            "answer": "Click Text.",
            "risk": [],
            "confidence": "high",
            "unmarked_visible": False,
            "also_ok": [],
        }
    )
    replies = [pick, point] * len(picked)
    brain = ReplayBrain({"picker": replies, "checker": replies})
    out = lb.run_live(brain, real, lessons, picked, max_wrong=0)
    assert len(out.outcomes) == 1 and out.outcomes[0].verdict == "wrong"
    assert out.stopped == "1 wrong points"
    assert set(lb.STAGES["risky"]) | set(lb.STAGES["normal"]) == set(lb.KINDS) - {"wrong_app"}


@pytest.mark.parametrize("screen", ["calc/fc_alignment.en", "calc/fc_borders.ar"])
def test_models_picking_the_tab_on_the_wrong_tab_is_not_a_point(
    real: TestSet, lessons: dict[str, Lesson], cases: list[lb.LessonCase], screen: str
) -> None:
    """The first live run's two wrong points: Format Cells open on another tab, both
    models agreed on the Numbers tab (mark 4), which is not the step's control."""
    case = _case(cases, "calc-decimal-places", screen)
    try:
        lb.screen_of(real, case)
    except DataError:
        pytest.skip(f"{screen} is not captured")
    pick = json.dumps({"lesson": "calc-decimal-places", "confidence": "high"})
    point = json.dumps(
        {
            "box": 4,
            "answer": "Open Numbers.",
            "risk": [],
            "confidence": "high",
            "unmarked_visible": False,
            "also_ok": [],
        }
    )
    replies = [pick, point]
    if screen.endswith(".ar"):  # the app is in another language: the step is asked first
        replies.insert(1, json.dumps({"step": 3, "confidence": "high"}))
    brain = ReplayBrain({"picker": replies, "checker": replies})
    out = asyncio.run(lb.live_outcome(brain, real, lessons, case))
    assert out.pointed is None and out.verdict == "right"
    assert out.note == "none/lesson_other_control"


def test_live_results_are_saved_and_can_be_reported_again(
    real: TestSet,
    lessons: dict[str, Lesson],
    cases: list[lb.LessonCase],
    tmp_path: Path,
) -> None:
    """Each live case is saved with what each model said and why, under a header with
    the commit and models; saved runs score and report again without models."""
    case = _case(cases, "calc-decimal-places", "calc/fc_numbers.en")
    try:
        lb.screen_of(real, case)
    except DataError:
        pytest.skip("calc/fc_numbers.en is not captured")
    agree = json.dumps({"lesson": "calc-decimal-places", "confidence": "high"})
    other = json.dumps({"lesson": None, "confidence": "high"})
    brain = ReplayBrain({"picker": [agree], "checker": [other]})
    out = asyncio.run(lb.live_outcome(brain, real, lessons, case))
    assert out.verdict == "refused" and out.note == "no lesson/no_agreed_lesson"
    assert out.pick is not None
    assert [p.get("lesson") for p in out.pick["picks"]] == ["calc-decimal-places", None]

    path = tmp_path / "run.jsonl"
    head = lb.header("test", {"picker": "anthropic:x", "checker": "google:y"}, {"stage": "normal"})
    lb.write_results(path, head, [out])
    head2, back = lb.read_results(path, cases)
    assert head2["setup"]["roles"]["checker"] == "google:y" and "commit" in head2
    assert back[0].to_json() == out.to_json()
    md = lb.report("t", back)
    assert "Should have pointed, did not:" in md
    assert "lesson: picker calc-decimal-places, checker none" in md
    assert "checker google:y" in lb.runs_line([head2])


def test_live_run_keeps_under_the_dollar_cap_and_can_go_on(
    real: TestSet,
    lessons: dict[str, Lesson],
    cases: list[lb.LessonCase],
    tmp_path: Path,
) -> None:
    """A run stops before a case that could pass the cap, keeps what was answered, and
    leaves a case without a reply from both models to be asked again."""
    case = _case(cases, "calc-decimal-places", "calc/fc_numbers.en")
    try:
        lb.screen_of(real, case)
    except DataError:
        pytest.skip("calc/fc_numbers.en is not captured")
    agree = json.dumps({"lesson": "calc-decimal-places", "confidence": "high"})
    other = json.dumps({"lesson": None, "confidence": "high"})
    replies = {"picker": [agree] * 9, "checker": [other] * 9}

    run = lb.run_live(ReplayBrain(replies), real, lessons, [case], cap=0.03)
    assert not run.outcomes and run.stopped.startswith("dollar cap")

    run = lb.run_live(ReplayBrain(replies), real, lessons, [case], cap=0.05)
    assert len(run.outcomes) == 1 and not run.stopped and not run.outcomes[0].missing

    silent = ReplayBrain({"picker": [agree] * 9, "checker": []})
    lost = lb.run_live(silent, real, lessons, [case] * 5)
    assert len(lost.outcomes) == 3 and "without a reply" in lost.stopped
    assert all(o.missing for o in lost.outcomes)
    assert lb.merged([run.outcomes, lost.outcomes]) == run.outcomes
    assert lb.merged([lost.outcomes, run.outcomes]) == run.outcomes

    path = tmp_path / "run.jsonl"
    lb.write_results(path, lb.header("t", {}, {}), run.outcomes)
    with pytest.raises(FileExistsError):
        lb.write_results(path, lb.header("t", {}, {}), run.outcomes)


def test_what_counts_as_a_missing_reply(cases: list[lb.LessonCase]) -> None:
    def outcome(*rounds: dict[str, str | None]) -> lb.Outcome:
        picks = [
            {"kind": "x", "picks": [{"role": r, "error": e} for r, e in x.items()]} for x in rounds
        ]
        return lb.Outcome(cases[0], None, None, "none/x", {"rounds": picks[1:]}, picks[0])

    both: dict[str, str | None] = {"picker": None, "checker": None}
    assert not outcome(both, both).missing
    # The optional grounder has no key: both models did answer.
    assert not outcome(both, both, {"grounder": "no_key"}).missing
    assert outcome(both, {"picker": None, "checker": "timeout"}).missing
    assert outcome(both, {"picker": None, "checker": "no_key"}, {"grounder": "no_key"}).missing
    assert outcome({"picker": "timeout", "checker": None}).missing
    # A quick check that failed and was asked again is the app's own way.
    assert not outcome(both, {"picker": None, "checker": "timeout"}, {"checker": None}).missing
    # A reply that came but couldn't be read is an answer, listed in the report.
    odd = outcome(both, {"picker": None, "checker": "bad_reply"})
    assert not odd.missing and odd.unreadable
    assert "couldn't be read (scored as it fell): 1" in lb.report("t", [odd])


# ------------------------------------------------- the app in another language


@pytest.fixture(scope="module")
def both_sets() -> list[tuple[dict[str, Lesson], list[lb.LessonCase]]]:
    return [(lb.load_lessons(d), lb.load_cases(d / "cases.toml")) for d in lb.SETS.values()]


def test_the_step_is_asked_only_when_the_app_is_in_another_language(
    real: TestSet, both_sets: list[tuple[dict[str, Lesson], list[lb.LessonCase]]]
) -> None:
    for lessons, cases in both_sets:
        for c in cases:
            lesson, screen = lessons[c.lesson], lb.screen_of(real, c)
            if not lb.reaches_lesson(lesson, screen):
                continue
            cands = tuple(Candidate.from_json(x) for x in screen.candidates)
            _, found = lb._proposal(lesson, screen, c)
            asked = needs_step_question(lesson, cands, found)
            assert asked == lb.other_language(lesson, c), c.id
            if asked and c.expect is not None:
                # The control must be in the text the models read.
                name = next(x.name for x in cands if x.id == c.expect)
                part = step_request(lesson, "", cands).messages[0].parts[0]
                assert isinstance(part, TextPart) and name in part.text, c.id


def test_an_open_menu_moves_a_lesson_on(real: TestSet) -> None:
    root = lb.SETS["languages"]
    lessons = lb.load_lessons(root)
    asked = [c for c in lb.load_cases(root / "cases.toml") if c.kind == "right_state"]
    assert len(asked) >= 10
    for c in asked:
        idx, _ = lb._proposal(lessons[c.lesson], lb.screen_of(real, c), c)
        assert idx + 1 == c.step == 2, c.id
