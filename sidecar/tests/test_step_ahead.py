"""The step after a typing step is asked while the person still types."""

from __future__ import annotations

import asyncio
import json
from typing import Any

import pytest

from isensei_sidecar.brain.types import TextPart
from isensei_sidecar.point import Decision, PointRequest, StepAhead, decide
from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.image import Bitmap
from isensei_sidecar.point.replay import ReplayBrain
from isensei_sidecar.point.typed_value import holds
from tests.point_fixtures import bgra_json, reply, snapshot, window_image

GOAL = "Set the size to 14 and make it bold"


def ahead_reply(box: int | None, typed: str | None = "14", **kw: Any) -> str:
    return json.dumps({**json.loads(reply(box, done=kw.pop("done", False), **kw)), "typed": typed})


FIELD, BOLD, DELETE = 6, 7, 11
TYPED = {"name": "Font Size", "control_type": "Edit", "typed": True}


def screen(value: str | None = "12", **changes: dict[str, Any]) -> dict[str, Any]:
    """The usual window with a text box for the size. `c7={...}` changes candidate 7."""
    snap = snapshot("en")
    by_id = {c["id"]: c for c in snap["candidates"]}
    by_id[FIELD] |= {"control_type": "Edit", "value": value}
    for key, change in changes.items():
        by_id[int(key[1:])] |= change
    return snap


def guide(
    then: list[tuple[str, str]],
    now: dict[str, Any] | None = None,
    first: tuple[str, str] | None = None,
    steps: list[dict[str, Any]] | None = None,
    guiding: bool = True,
    **request: Any,
) -> tuple[Decision, ReplayBrain, int]:
    """Two questions of a guide with typing in between. Returns the second answer and how
    many times each model had been asked when the second question came."""
    replies = [first or (reply(FIELD, "Type 14."), reply(FIELD)), *then]
    brain = ReplayBrain({"picker": [r[0] for r in replies], "checker": [r[1] for r in replies]})

    async def go() -> tuple[Decision, int]:
        ahead = StepAhead()
        one = PointRequest.from_json({"question": GOAL, "snapshot": screen(), "guiding": guiding})
        ahead.start(brain, one, await decide(brain, one))
        for _ in range(5):
            await asyncio.sleep(0)
        asked = len(brain.requests)
        two = PointRequest.from_json(
            {
                "question": GOAL,
                "snapshot": now or screen("14"),
                "guiding": True,
                "guide": {"steps": steps or [TYPED]},
                **request,
            }
        )
        return await ahead.take(two) or await decide(brain, two), asked

    d, asked = asyncio.run(go())
    return d, brain, asked


GO_BOLD = (ahead_reply(BOLD), ahead_reply(BOLD))
GO_ITALIC = (reply(8, done=False), reply(8, done=False))


def test_the_next_step_is_ready_when_the_typing_ends() -> None:
    d, brain, asked = guide([GO_BOLD])
    assert d.action == "point" and d.target is not None and d.target.name == "Bold"
    assert asked == len(brain.requests) == 2  # nothing asked after the typing
    parts = brain.requests[1][1].messages[0].parts
    said = " ".join(p.text for p in parts if isinstance(p, TextPart))
    assert "is typing in that field now" in said and '"typed_in_it": true' in said
    assert "The screenshot shows the app now" not in said


def test_the_answer_has_the_numbers_of_the_new_screen() -> None:
    now = screen("14")
    for c in now["candidates"]:
        c["id"] += 100
    d, _, _ = guide([GO_BOLD], now)
    assert d.target is not None and d.target.id == BOLD + 100


@pytest.mark.parametrize(
    "now",
    [
        screen("14", c8={"enabled": False}),  # something else changed
        screen("14", c8={"name": "Slanted"}),
        screen("14", c5={"value": "Arial"}),
        screen(""),  # nothing in the field
        screen(None),  # can't tell what is in it
        screen("14") | {"candidates": screen("14")["candidates"][:-1]},
    ],
)
def test_on_a_changed_screen_it_asks_again(now: dict[str, Any]) -> None:
    d, brain, _ = guide([GO_BOLD, GO_ITALIC], now)
    assert d.target is not None and d.target.id == 8
    assert len(brain.requests) == 3


@pytest.mark.parametrize(
    "ahead",
    [
        (
            ahead_reply(None, done=True),
            ahead_reply(None, done=True),
        ),  # finished: look at the result first
        (ahead_reply(None), ahead_reply(None)),
        (ahead_reply(DELETE), ahead_reply(DELETE)),  # a risky step
        (ahead_reply(FIELD), ahead_reply(FIELD)),  # the same field again
        ("no idea", ahead_reply(BOLD)),
    ],
)
def test_only_a_plain_point_is_used(ahead: tuple[str, str]) -> None:
    d, brain, _ = guide([ahead, GO_ITALIC])
    assert d.target is not None and d.target.id == 8
    assert len(brain.requests) == 3


@pytest.mark.parametrize(
    "steps",
    [
        [TYPED | {"typed": False}],
        [TYPED, TYPED],
        [{"name": "Bold", "control_type": "Button", "typed": False}],
    ],
)
def test_another_step_than_expected_asks_again(steps: list[dict[str, Any]]) -> None:
    d, _, _ = guide([GO_BOLD, GO_ITALIC], steps=steps)
    assert d.target is not None and d.target.id == 8


def test_another_question_asks_again() -> None:
    d, _, _ = guide([GO_BOLD, GO_ITALIC], question="Make it italic")
    assert d.target is not None and d.target.id == 8


def test_only_a_guide_at_a_field_asks_ahead() -> None:
    _, _, asked = guide([GO_BOLD], guiding=False)
    assert asked == 1
    _, _, asked = guide([GO_BOLD], first=(reply(BOLD), reply(BOLD)))
    assert asked == 1


def drawn(*rects: Rect) -> dict[str, Any]:
    img: Bitmap = window_image()
    for r in rects:
        img.fill(r, (200, 0, 0))
    return screen("14") | {"image": bgra_json(img)}


def test_only_the_field_may_look_different() -> None:
    inside = Rect(206, 34, 250, 54)  # the text in the field
    _, brain, _ = guide([GO_BOLD], drawn(inside))
    assert len(brain.requests) == 2
    message = Rect(300, 400, 303, 402)  # a tick, or a message that no control tells of
    for now in (drawn(inside, message), screen("14") | {"image": None}):
        d, brain, _ = guide([GO_BOLD, GO_ITALIC], now)
        assert d.target is not None and d.target.id == 8 and len(brain.requests) == 3


@pytest.mark.parametrize(
    ("picker", "checker", "typed"),
    [
        ("14", "14", "0"),  # a wrong value
        ("14", "14", "1"),  # still typing
        ("14", "12", "14"),  # they don't expect the same
        ("14", None, "14"),  # one can't tell
        (None, None, "Hello"),
    ],
)
def test_a_value_they_did_not_expect_is_looked_at(
    picker: str | None, checker: str | None, typed: str
) -> None:
    ahead = (ahead_reply(BOLD, picker), ahead_reply(BOLD, checker))
    d, brain, _ = guide([ahead, GO_ITALIC], screen(typed))
    assert d.target is not None and d.target.id == 8
    assert len(brain.requests) == 3


@pytest.mark.parametrize(
    ("expected", "now", "before", "same"),
    [
        ("3 cm", "3.00 cm", "2.00 cm", True),
        ("3 cm", "3", "2.00 cm", True),
        ("3 سم", "3٫0 سم", "2.00 سم", True),
        ("3 cm", "\u200f3,00 سم", "2.00 سم", True),
        ("555 0199", "555 0199", None, True),
        ("garden ", "Garden", None, True),
        ("3 cm", "3", '0.79"', False),  # that would be 3 inches
        ("3 cm", "3", None, False),
        ("3", "3.00 cm", "2.00 cm", False),
        ("3 cm", "0.00 cm", "2.00 cm", False),
        ("3 cm", "30", "2.00 cm", False),
        ("1", "1,000", None, False),
        ("5", "-5", None, False),
        ("0199", "199", None, False),
        ("0199", "0199", None, True),
        ("Garden", "Gard", None, False),
        ("20 May", "20", "18 May", False),
        ("20 مايو", "20", "18 مايو", False),
        ("20 May", "20 May", "18 May", True),
        ("", "", None, False),
    ],
)
def test_what_counts_as_the_expected_value(
    expected: str, now: str, before: str | None, same: bool
) -> None:
    assert holds(expected, now, before) is same


def test_the_picture_is_not_kept_after_the_guide() -> None:
    async def go() -> StepAhead:
        brain = ReplayBrain({"picker": [GO_BOLD[0]], "checker": [GO_BOLD[1]]})
        ahead = StepAhead()
        one = PointRequest.from_json({"question": GOAL, "snapshot": screen(), "guiding": True})
        there = ReplayBrain({"picker": [reply(FIELD)], "checker": [reply(FIELD)]})
        ahead.start(brain, one, await decide(there, one))
        assert ahead._asked is not None and ahead._forget is not None
        ahead.drop()
        return ahead

    ahead = asyncio.run(go())
    assert (ahead._asked, ahead._field, ahead._task, ahead._forget) == (None, None, None, None)
