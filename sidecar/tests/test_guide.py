"""Step-by-step guide: what the models are told, "done", and staying with the lesson or
page the guide started from."""

from __future__ import annotations

import asyncio
from dataclasses import replace
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

from isensei_sidecar.brain.config import RoleConfig
from isensei_sidecar.docs import Docs
from isensei_sidecar.docs import Library as DocLibrary
from isensei_sidecar.lessons import Lessons, Library
from isensei_sidecar.point import Decision, PointRequest, decide
from isensei_sidecar.point.replay import ReplayBrain
from isensei_sidecar.point.types import RequestError
from tests.point_fixtures import reply, snapshot
from tests.test_docs import SHEET_PAGE, write
from tests.test_docs import texts as text_of
from tests.test_lessons import SAVE_LESSON, SORT_LESSON, snap, write_lesson

SHEET = {"name": "Sheet", "control_type": "MenuItem"}


def request(guide: Any, snapshot_: dict[str, Any] | None = None, **kw: Any) -> PointRequest:
    obj = {"question": "Sort my list from A to Z", "snapshot": snapshot_ or snap(), **kw}
    if guide is not None:
        obj["guide"] = guide
    return PointRequest.from_json(obj)


def run(guide: Any, **replies: list[str]) -> tuple[Decision, ReplayBrain]:
    brain = ReplayBrain(replies)
    return asyncio.run(decide(brain, request(guide, snapshot()))), brain


# ------------------------------------------------------------- the models' part


def test_steps_done_are_told_and_a_next_step_points() -> None:
    steps = [SHEET, {"name": "Name <Box>", "control_type": "Edit", "typed": True}]
    d, brain = run(
        {"steps": steps}, picker=[reply(10, done=False)], checker=[reply(10, done=False)]
    )
    assert d.action == "point" and not d.done and "done" not in d.to_json()
    sent = text_of(brain, 0)
    assert '{"step": 1, "pressed": "Sheet", "type": "MenuItem"}' in sent
    assert '"typed_in_it": true' in sent and "<Box>" not in sent
    schema = brain.requests[0][1].json_schema
    assert schema is not None and "done" in schema["required"]


GEMINI = RoleConfig("checker", "gemini", "gemini-3.6-flash")


class RealRoles(ReplayBrain):
    """Recorded replies from a checker that can think less."""

    checker = GEMINI

    @property
    def config(self) -> Any:
        return SimpleNamespace(roles={**super().config.roles, "checker": self.checker})


def test_a_checker_that_thinks_less_and_agrees_is_asked_once() -> None:
    brain = RealRoles({"picker": [reply(10)], "checker": [reply(10)]})
    d = asyncio.run(decide(brain, request({"steps": [SHEET]}, snapshot())))
    assert d.action == "point"
    assert [r.light for _, r in brain.requests] == [("checker",)]


@pytest.mark.parametrize("hasty", [reply(7), reply(None, done=True)])
def test_a_hasty_checker_that_disagrees_is_asked_again_properly(hasty: str) -> None:
    brain = RealRoles({"picker": [reply(10)], "checker": [hasty, reply(10)]})
    d = asyncio.run(decide(brain, request({"steps": [SHEET]}, snapshot())))
    assert d.action == "point" and d.reason == "agreed"
    assert [(roles, r.light) for roles, r in brain.requests] == [
        (("picker", "checker"), ("checker",)),
        (("checker",), ()),
    ]


def test_only_a_guide_with_a_quick_checker_is_asked_that_way() -> None:
    brain = RealRoles({"picker": [reply(10)], "checker": [reply(10)]})
    asyncio.run(decide(brain, request(None, snapshot())))
    assert brain.requests[0][1].light == ()

    class OwnEffort(RealRoles):
        checker = replace(GEMINI, effort="high")

    brain = OwnEffort({"picker": [reply(10)], "checker": [reply(10)]})
    asyncio.run(decide(brain, request({"steps": [SHEET]}, snapshot())))
    assert brain.requests[0][1].light == ()


def test_a_single_question_is_asked_as_before() -> None:
    _, brain = run(None, picker=[reply(7)], checker=[reply(7)])
    assert "steps_done" not in text_of(brain, 0)
    schema = brain.requests[0][1].json_schema
    assert schema is not None and "done" not in schema["properties"]
    assert brain.requests[0][1].light == ()


def test_done_needs_both_models() -> None:
    finished = reply(None, "Your list is sorted.", done=True)
    d, _ = run({"steps": [SHEET]}, picker=[finished], checker=[finished])
    assert (d.action, d.reason, d.done) == ("none", "done", True)
    assert d.explanation == "Your list is sorted." and d.to_json()["done"] is True

    for picker, checker in (
        (finished, reply(10, done=False)),
        (reply(10, done=False), finished),
        (finished, reply(None, "Press Enter.", done=False)),
        (finished, reply(None, "Sorted.", confidence="low", done=True)),
        (finished, reply(7, done=True)),
        (finished, reply(None, "Sorted.", unmarked=True, done=True)),
    ):
        d, _ = run({"steps": [SHEET]}, picker=[picker], checker=[checker])
        assert (d.action, d.reason, d.done) == ("not_sure", "done_unsure", False)


def test_a_step_in_words_needs_both_models() -> None:
    step = reply(None, "Press Ctrl+S.", done=False, step=True)
    lost = reply(None, "I can't see the next step.", done=False, step=False)
    d, _ = run({"steps": [SHEET]}, picker=[step], checker=[step])
    assert d.action == "none" and d.step_in_words and d.to_json()["step_in_words"] is True
    for picker, checker in ((step, lost), (lost, step), (lost, lost)):
        d, _ = run({"steps": [SHEET]}, picker=[picker], checker=[checker])
        assert d.action == "none" and not d.step_in_words
        assert "step_in_words" not in d.to_json()


def test_done_outside_a_guide_means_nothing() -> None:
    both = reply(7, done=True)
    d, _ = run(None, picker=[both], checker=[both])
    assert d.action == "point" and not d.done


@pytest.mark.parametrize(
    "guide",
    [
        [],
        {"steps": []},
        {"steps": ["Sheet"]},
        {"steps": [SHEET], "lesson": {"id": "x", "step": -1}},
        {"steps": [SHEET], "doc": "howto.md"},
    ],
)
def test_bad_guides_are_refused(guide: Any) -> None:
    with pytest.raises(RequestError):
        request(guide)


# ------------------------------------------------------------- following a lesson


def lesson_guide(done: int, lesson: str = "sort-ascending") -> dict[str, Any]:
    return {"steps": [SHEET], "lesson": {"id": lesson, "step": done}}


@pytest.fixture
def lessons(tmp_path: Path) -> Lessons:
    write_lesson(tmp_path, SORT_LESSON, image=True)
    write_lesson(tmp_path, SAVE_LESSON)
    return Lessons(Library([tmp_path]))


def test_next_lesson_step_without_choosing_the_lesson_again(lessons: Lessons) -> None:
    brain = ReplayBrain({"picker": [reply(13)], "checker": [reply(13)]})
    d = asyncio.run(lessons.answer(brain, request(lesson_guide(1), snap(menu_open=True))))
    assert d is not None and d.action == "point" and d.lesson is not None
    assert d.target is not None and d.target.id == 13 and d.lesson.step == 2
    assert len(brain.requests) == 1


def test_a_pressed_step_is_not_shown_again(lessons: Lessons) -> None:
    # The menu didn't open: the next step is said in words, never step 1 again.
    none = reply(None, "")
    brain = ReplayBrain({"picker": [none], "checker": [none]})
    d = asyncio.run(lessons.answer(brain, request(lesson_guide(1))))
    assert d is not None and d.action == "none" and d.lesson is not None
    assert d.lesson.step == 2 and d.explanation == "Choose Sort Ascending."
    assert d.step_in_words


def test_after_the_last_step_both_models_say_done(lessons: Lessons) -> None:
    done = reply(None, "Your list is sorted.", done=True)
    brain = ReplayBrain({"picker": [done], "checker": [done]})
    d = asyncio.run(lessons.answer(brain, request(lesson_guide(2))))
    assert d is not None and d.done and d.source == "lesson"
    # One more thing to do that the lesson doesn't have: the models' own answer.
    more = reply(7, done=False)
    brain = ReplayBrain({"picker": [more], "checker": [more]})
    d = asyncio.run(lessons.answer(brain, request(lesson_guide(2))))
    assert d is not None and d.action == "point" and d.source == "model" and d.best_guess


def test_a_guide_without_a_lesson_does_not_look_for_one(lessons: Lessons) -> None:
    brain = ReplayBrain({})
    for guide in ({"steps": [SHEET]}, lesson_guide(1, "removed")):
        assert asyncio.run(lessons.answer(brain, request(guide))) is None
    assert not brain.requests


# ------------------------------------------------------------- following a page

PAGE = {"file": "sheet/howto.md", "section": "Sort a list from A to Z"}


@pytest.fixture
def docs(tmp_path: Path) -> Docs:
    write(tmp_path, "sheet/howto.md", SHEET_PAGE)
    return Docs(DocLibrary([tmp_path]))


def test_next_step_of_the_page_without_searching_again(docs: Docs) -> None:
    both = reply(10, "Choose Sort Ascending.", done=False)
    brain = ReplayBrain({"picker": [both], "checker": [both]})
    d = asyncio.run(docs.answer(brain, request({"steps": [SHEET], "doc": PAGE})))
    assert d is not None and d.action == "point" and d.source == "docs"
    assert len(brain.requests) == 1
    assert "choose Sort Ascending" in text_of(brain, 0) and "steps_done" in text_of(brain, 0)


def test_a_page_step_that_is_not_on_screen_is_said_in_words(docs: Docs) -> None:
    words = reply(None, "Choose Sort Ascending in the Sheet menu.", done=False)
    brain = ReplayBrain({"picker": [words], "checker": [words]})
    d = asyncio.run(docs.answer(brain, request({"steps": [SHEET], "doc": PAGE})))
    assert d is not None and (d.action, d.reason) == ("none", "docs_not_on_screen")
    assert d.explanation.startswith("Choose Sort") and d.doc is not None and not d.done


def test_a_page_guide_can_be_done(docs: Docs) -> None:
    done = reply(None, "Your list is sorted.", done=True)
    brain = ReplayBrain({"picker": [done], "checker": [done]})
    d = asyncio.run(docs.answer(brain, request({"steps": [SHEET], "doc": PAGE})))
    assert d is not None and d.done and d.source == "docs"


def test_a_removed_page_leaves_the_guide_to_the_models(docs: Docs) -> None:
    brain = ReplayBrain({})
    gone = {"steps": [SHEET], "doc": {"file": "gone.md", "section": ""}}
    assert asyncio.run(docs.answer(brain, request(gone))) is None
    assert asyncio.run(docs.answer(brain, request({"steps": [SHEET]}))) is None
    assert not brain.requests
