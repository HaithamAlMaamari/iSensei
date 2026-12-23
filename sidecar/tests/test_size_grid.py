"""Writer's grid of table sizes: the pointer goes to the square for the size asked for."""

from __future__ import annotations

import asyncio
import json
import sys
from typing import Any

import pytest

from isensei_sidecar.brain.types import ImagePart
from isensei_sidecar.point import Decision, PointRequest, SizeAhead, decide
from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.replay import ReplayBrain
from isensei_sidecar.point.size_grid import SIZE_SYSTEM, SizeGrid
from tests.point_fixtures import WINDOW, reply, snapshot

GRID = 20
AT = Rect(WINDOW.left + 400, WINDOW.top + 100, WINDOW.left + 551, WINDOW.top + 326)
LTR, RTL = "sizes: 10 columns x 15 rows", "sizes: 10 columns x 15 rows, from right"


def size(columns: int | None, rows: int | None, confidence: str = "high") -> str:
    return json.dumps({"columns": columns, "rows": rows, "confidence": confidence})


def run(
    picker: str, checker: str, question: str = "Add a table", value: str = LTR
) -> tuple[Decision, ReplayBrain]:
    snap: dict[str, Any] = snapshot("en")
    grid = {
        "id": GRID,
        "source": "uia",
        "control_type": "Custom",
        "name": "Table",
        "value": value,
        "rect": AT.to_json(),
    }
    snap["candidates"] = [*snap["candidates"], grid]
    # The grid holds nothing, so medium is enough to choose it.
    brain = ReplayBrain(
        {
            "picker": [reply(GRID, "Drag to 4 x 9.", confidence="medium"), picker],
            "checker": [reply(GRID), checker],
        }
    )
    request = PointRequest.from_json({"question": question, "snapshot": snap})
    return asyncio.run(decide(brain, request)), brain


@pytest.mark.parametrize(
    ("value", "columns", "rows", "square"),
    [
        (LTR, 1, 1, (0, 0)),
        (LTR, 4, 3, (3, 2)),
        (LTR, 10, 15, (9, 14)),
        (RTL, 1, 1, (9, 0)),
        (RTL, 5, 2, (5, 1)),
    ],
)
def test_the_pointer_goes_to_the_square_of_that_size(
    value: str, columns: int, rows: int, square: tuple[int, int]
) -> None:
    d, brain = run(size(columns, rows), size(columns, rows), value=value)
    assert d.action == "point" and d.target is not None and d.target.id == GRID
    x, y = d.target.rect.center()
    assert (int((x - AT.left) // 15.1), int((y - AT.top) // 15.07)) == square
    assert d.explanation.startswith(f"Press the square in column {columns}, row {rows},")
    assert "later" not in d.explanation
    assert [r.kind for r in d.rounds] == ["full", "size"]
    asked = brain.requests[1][1].messages[0].parts
    assert not any(isinstance(p, ImagePart) for p in asked)


def test_a_number_that_was_not_said_becomes_a_small_one() -> None:
    d, _ = run(size(5, None), size(5, None), "حط لي جدول فيه 5 أعمدة", RTL)
    assert d.action == "point"
    assert d.explanation.startswith("اضغط المربع في العمود 5 والصف 2")
    assert "جدولًا أكبر" in d.explanation


def test_a_table_with_no_size_given_is_two_by_two_however_sure_they_are() -> None:
    d, _ = run(size(None, None, "low"), size(None, None), "Put a table here")
    assert d.action == "point"
    assert d.explanation.startswith("Press the square in column 2, row 2")
    assert "For a bigger table, press a square further along or down" in d.explanation


@pytest.mark.parametrize(
    ("picker", "checker", "reason"),
    [
        (size(4, 3), size(3, 4), "size_unclear"),
        (size(4, 3), size(4, None), "size_unclear"),
        (size(4, 3, "low"), size(4, 3), "size_unclear"),
        (size(5, None, "low"), size(5, None), "size_unclear"),
        (size(None, None, "low"), size(None, 3), "size_unclear"),
        (size(4, 3), "no idea", "size_unclear"),
        (size(0, 3), size(0, 3), "size_unclear"),
        (size(12, 3), size(12, 3), "size_too_big"),
    ],
)
def test_no_square_unless_both_read_the_same_size(picker: str, checker: str, reason: str) -> None:
    d, _ = run(picker, checker)
    assert d.action == "not_sure" and d.reason == reason and d.target is None


def test_only_the_size_grid_is_one() -> None:
    snap = PointRequest.from_json({"question": "x", "snapshot": snapshot("en")}).snapshot
    assert not any(SizeGrid.of(c) for c in snap.candidates)


# --- the size read while the person presses the Table button ---

PRESSED = {"name": "table", "control_type": "SplitButton", "typed": False}
GOAL = "A table with 5 columns"


def writer(grids: int = 0, button: str = "Table", module: str = "writer") -> dict[str, Any]:
    snap: dict[str, Any] = snapshot("en")
    snap["window"]["module"] = module
    snap["candidates"][6] |= {"name": button, "control_type": "SplitButton"}
    grid = {
        "source": "uia",
        "control_type": "Custom",
        "name": "Table",
        "value": LTR,
        "rect": AT.to_json(),
    }
    snap["candidates"] += [{"id": GRID + i, **grid} for i in range(grids)]
    return snap


def table_guide(
    then: list[tuple[str, str]],
    sizes: tuple[str, str] = (size(5, None), size(5, None)),
    first: dict[str, Any] | None = None,
    second: dict[str, Any] | None = None,
    **guide: Any,
) -> tuple[Decision, list[str]]:
    """Two questions of a guide, with time for the size in between. Returns the second
    answer and what the models were asked: `full` questions and `size` ones."""
    replies = [(reply(7), reply(7)), sizes, *then]
    brain = ReplayBrain({"picker": [r[0] for r in replies], "checker": [r[1] for r in replies]})
    one = {"question": GOAL, "snapshot": writer(), "guiding": True, **(first or {})}
    two = {
        "question": GOAL,
        "snapshot": writer(1),
        "guiding": True,
        "guide": {"steps": [PRESSED], **guide},
        **(second or {}),
    }

    async def go() -> Decision:
        ahead = SizeAhead()
        request = PointRequest.from_json(one)
        ahead.start(brain, request, await decide(brain, request, ahead))
        await asyncio.sleep(0)
        await asyncio.sleep(0)
        return await decide(brain, PointRequest.from_json(two), ahead)

    d = asyncio.run(go())
    asked = ["size" if r.system == SIZE_SYSTEM else "full" for _, r in brain.requests]
    return d, asked


GRID_REPLY = (reply(GRID), reply(GRID))
BOLD_REPLY = (reply(7), reply(7))


def test_the_size_is_read_while_the_person_presses_the_button() -> None:
    d, asked = table_guide([GRID_REPLY], doc={"file": "tables.md", "section": "Add"})
    assert d.action == "point" and "column 5, row 2" in d.explanation
    assert asked == ["full", "size", "full"]


def press_table(language: str = "en", **more: Any) -> Decision:
    says = reply(7, "Press Table to open the Insert Table window.")
    brain = ReplayBrain({"picker": [says], "checker": [reply(7)]})
    params = {"question": GOAL, "language": language, "snapshot": writer(), "guiding": True}
    return asyncio.run(decide(brain, PointRequest.from_json(params | more)))


@pytest.mark.parametrize(
    ("language", "words"),
    [
        ("en", "Press the Table button. A grid of squares opens, where you pick the table's size."),
        ("ar", "اضغط زر الجدول. ستظهر شبكة مربعات تختار منها حجم الجدول."),
    ],
)
def test_a_guide_says_that_the_table_button_opens_the_grid(language: str, words: str) -> None:
    d = press_table(language)
    assert d.action == "point" and d.target is not None and d.target.id == 7
    assert d.explanation == words


@pytest.mark.parametrize(
    "other",
    [
        {"guiding": False},
        {"snapshot": writer(button="Jumble")},
        {"snapshot": writer(module="calc")},
        {"snapshot": writer(1)},
    ],
)
def test_any_other_button_keeps_the_words_of_the_models(other: dict[str, Any]) -> None:
    assert "Insert Table window" in press_table(**other).explanation


def test_a_size_that_could_not_be_read_ahead_is_asked_for_again() -> None:
    again = (size(5, None), size(5, None))
    d, asked = table_guide([GRID_REPLY, again], sizes=("!timeout", size(5, None)))
    assert d.action == "point" and asked == ["full", "size", "full", "size"]


@pytest.mark.parametrize(
    "first",
    [
        {"guiding": False},
        {"snapshot": writer(button="Jumble")},
        {"snapshot": writer(module="calc")},
        {"snapshot": writer(1)},
    ],
)
def test_the_size_is_read_ahead_only_for_the_table_button(first: dict[str, Any]) -> None:
    sizes = (size(5, None), size(5, None))
    d, asked = table_guide([sizes], (reply(GRID), reply(GRID)), first)
    assert d.action == "point" and asked == ["full", "full", "size"]


def test_a_size_read_for_another_goal_is_not_used() -> None:
    ten = (size(10, None), size(10, None))
    d, asked = table_guide([GRID_REPLY, ten], second={"question": "A table with 10 columns"})
    assert "column 10" in d.explanation and asked == ["full", "size", "full", "size"]


def test_a_slow_size_is_not_waited_for(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(sys.modules[SizeAhead.__module__], "SIZE_AHEAD_SECONDS", 0.01)

    async def go() -> Any:
        ahead = SizeAhead()
        ahead._question = GOAL
        ahead._task = asyncio.create_task(asyncio.sleep(5, ()))
        return await ahead.take(GOAL)

    assert asyncio.run(go()) is None


# --- the square of the grid that the Table button has just opened ---


def test_the_square_shows_after_the_press_without_asking_about_the_screen() -> None:
    d, asked = table_guide([])
    assert d.action == "point" and d.reason == "opened_grid"
    assert d.explanation.startswith("Press the square in column 5, row 2,")
    assert [r.kind for r in d.rounds] == ["size"]
    assert asked == ["full", "size"]


@pytest.mark.parametrize(
    "sizes",
    [
        (size(None, None), size(None, None)),
        (size(5, None), size(5, 5)),
        (size(5, None, "low"), size(5, None)),
        (size(12, None), size(12, None)),
    ],
)
def test_without_an_agreed_size_the_screen_is_asked_about(sizes: tuple[str, str]) -> None:
    d, asked = table_guide([BOLD_REPLY], sizes)
    assert d.target is not None and d.target.id == 7
    assert [r.kind for r in d.rounds] == ["full"] and asked == ["full", "size", "full"]


@pytest.mark.parametrize(
    "guide",
    [
        {"steps": [PRESSED, {"name": "Bold", "control_type": "Button"}]},
        {"steps": [{"name": "Table", "control_type": "MenuItem"}]},
        {"doc": {"file": "tables.md", "section": "Add"}},
        {"lesson": {"id": "tables", "step": 1}},
    ],
)
def test_a_grid_opened_some_other_way_is_asked_about(guide: dict[str, Any]) -> None:
    d, asked = table_guide([BOLD_REPLY], **guide)
    assert d.target is not None and d.target.id == 7 and asked == ["full", "size", "full"]


def test_two_grids_are_asked_about() -> None:
    d, asked = table_guide([BOLD_REPLY], second={"snapshot": writer(2)})
    assert d.target is not None and d.target.id == 7 and asked == ["full", "size", "full"]
