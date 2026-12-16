"""Recorded lessons on the captured Calc and Writer screens.

The lessons under ``pointing/lessons/`` are written the way the recorder writes them
(no pictures). ``pointing/lessons/cases.toml`` says, for each lesson and screen, what
iSensei should point at or that it should not point. These tests run the free part
(no models): the app check, the step finder and the exact-match shortcut.
"""

from __future__ import annotations

import asyncio
import json

import pytest
from isensei_sidecar.lessons import Lesson, load_lesson
from isensei_sidecar.lessons.match import current_step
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
    return next(c for c in cases if c.lesson == lesson and c.screen == screen)


def test_all_bench_lessons_load(lessons: dict[str, Lesson]) -> None:
    folders = sorted(p.parent for p in LESSONS.glob("*/*/lesson.toml"))
    assert len(folders) == len(lessons) >= 3
    for folder in folders:
        assert load_lesson(folder).id == folder.name


def test_cases_cover_every_calc_and_writer_screen(
    real: TestSet, lessons: dict[str, Lesson], cases: list[lb.LessonCase]
) -> None:
    screens = {f"{a}/{s}.{u}" for (a, s, u) in real.screens if a in ("calc", "writer")}
    if not screens:
        pytest.skip("no Calc or Writer screens captured")
    for lid in ("calc-sort-descending", "calc-decimal-places", "calc-decimal-places-ar"):
        covered = {c.screen for c in cases if c.lesson == lid}
        assert screens <= covered, sorted(screens - covered)
    assert {c.lesson for c in cases} <= set(lessons)


def test_exact_shortcut_wrong_rate_and_its_known_miss(
    real: TestSet, lessons: dict[str, Lesson], cases: list[lb.LessonCase]
) -> None:
    """With the shortcut switched on, every wrong point across all cases is listed here.
    The one known miss is a stale lesson whose old control name now belongs to another
    control: the reason the shortcut is off by default and the models judge each step."""
    outcomes = [lb.local_outcome(real, lessons, c) for c in cases]
    wrong = {o.case.id for o in outcomes if o.verdict == "wrong"}
    assert wrong == {"calc-decimal-places-renamed@calc/fc_numbers.en"}
    assert lb.tally(outcomes)["all"].rate("wrong") < 0.02
    for o in outcomes:
        if o.case.kind == "right_state":
            assert o.pointed == o.case.expect, o.case.id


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
