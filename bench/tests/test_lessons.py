"""Recorded lessons against real captured Calc screens, with no model calls.

The lessons under ``pointing/lessons/`` are written by hand the way the recorder writes
them (no pictures). These checks cover the part that runs without models: which step
the person is on, and whether its control is found exactly and only once. A lesson
recorded in one UI language must never match the other language's screen on its own;
the models handle that case.
"""

from __future__ import annotations

import pytest
from isensei_sidecar.lessons import Lesson, load_lesson
from isensei_sidecar.lessons.match import current_step, find_target
from isensei_sidecar.point.types import Candidate

from isensei_bench.load import DATA_DIR, TestSet

LESSONS = DATA_DIR / "lessons"


def _lesson(lesson_id: str) -> Lesson:
    return load_lesson(LESSONS / "calc" / lesson_id)


def _candidates(real: TestSet, state: str, ui: str) -> tuple[Candidate, ...]:
    screen = real.screens.get(("calc", state, ui))
    if screen is None:
        pytest.skip(f"calc/{state}.{ui} is not captured")
    return tuple(Candidate.from_json(c) for c in screen.candidates)


def test_all_bench_lessons_load() -> None:
    folders = sorted(p.parent for p in LESSONS.glob("*/*/lesson.toml"))
    assert folders
    for folder in folders:
        lesson = load_lesson(folder)
        assert lesson.id == folder.name
        assert lesson.process == "soffice.bin"


# (lesson, screen state, screen UI language, expected step index, expected mark id or None)
CASES: list[tuple[str, str, str, int, int | None]] = [
    # Nothing opened yet: step 1, the menu bar item, found by name alone.
    ("calc-sort-descending", "main", "en", 0, 12),
    ("calc-decimal-places", "main", "en", 0, 9),
    # Sort dialog open: three "Descending" buttons; the group picks Sort Key 1.
    ("calc-sort-descending", "sort", "en", 2, 9),
    # Format Cells open: the spinner, not OK, since both are on the same screen.
    ("calc-decimal-places", "fc_numbers", "en", 2, 42),
    # A lesson recorded in Arabic works on the Arabic screen the same way.
    ("calc-decimal-places-ar", "fc_numbers", "ar", 2, 42),
    ("calc-decimal-places-ar", "main", "ar", 0, 9),
    # Another UI language: nothing matches, the lesson starts at step 1 for the models.
    ("calc-sort-descending", "sort", "ar", 0, None),
    ("calc-decimal-places", "fc_numbers", "ar", 0, None),
    ("calc-decimal-places-ar", "fc_numbers", "en", 0, None),
]


@pytest.mark.parametrize(("lesson_id", "state", "ui", "step", "mark"), CASES)
def test_step_and_target_on_captured_screens(
    real: TestSet, lesson_id: str, state: str, ui: str, step: int, mark: int | None
) -> None:
    lesson = _lesson(lesson_id)
    cands = _candidates(real, state, ui)
    at, found = current_step(lesson, cands, last_pointed=None)
    assert at == step
    target = lesson.steps[at].target
    assert target is not None
    match = found.get(at) or find_target(target, cands)
    if mark is None:
        assert match.found == "absent"
    else:
        assert match.found == "exact"
        assert match.candidate is not None and match.candidate.id == mark


def test_after_pointing_moves_to_the_next_step(real: TestSet) -> None:
    lesson = _lesson("calc-sort-descending")
    cands = _candidates(real, "sort", "en")
    at, found = current_step(lesson, cands, last_pointed=2)
    assert at == 3
    match = found[3]
    assert match.found == "exact" and match.candidate is not None
    assert match.candidate.id == 29  # OK in the Sort dialog


def test_no_lesson_step_points_at_a_wrong_control(real: TestSet) -> None:
    """Across every captured Calc screen, an exact match is always the recorded control."""
    for lesson_dir in sorted(p.parent for p in LESSONS.glob("calc/*/lesson.toml")):
        lesson = load_lesson(lesson_dir)
        for (app, _state, _ui), screen in real.screens.items():
            if app != "calc":
                continue
            cands = tuple(Candidate.from_json(c) for c in screen.candidates)
            for s in lesson.steps:
                if s.target is None:
                    continue
                m = find_target(s.target, cands)
                if m.found == "exact":
                    assert m.candidate is not None
                    assert m.candidate.name.casefold() == s.target.name.casefold()
                    assert m.candidate.control_type == s.target.control_type
