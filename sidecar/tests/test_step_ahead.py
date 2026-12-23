"""The step after a typing step is asked while the person still types."""

from __future__ import annotations

import asyncio
from typing import Any

import pytest

from isensei_sidecar.brain.types import TextPart
from isensei_sidecar.point import Decision, PointRequest, StepAhead, decide
from isensei_sidecar.point.replay import ReplayBrain
from tests.point_fixtures import reply, snapshot

GOAL = "Set the size to 14 and make it bold"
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


GO_BOLD = (reply(BOLD, done=False), reply(BOLD, done=False))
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
        (reply(None, done=True), reply(None, done=True)),  # finished: look at the result first
        (reply(None, done=False), reply(None, done=False)),
        (reply(DELETE, done=False), reply(DELETE, done=False)),  # a risky step
        (reply(FIELD, done=False), reply(FIELD, done=False)),  # the same field again
        ("no idea", reply(BOLD, done=False)),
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
