"""Writer's grid of table sizes: the pointer goes to the square for the size asked for."""

from __future__ import annotations

import asyncio
import json
from typing import Any

import pytest

from isensei_sidecar.brain.types import ImagePart
from isensei_sidecar.point import Decision, PointRequest, decide
from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.replay import ReplayBrain
from isensei_sidecar.point.size_grid import SizeGrid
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
    assert "لاحقًا" in d.explanation


def test_a_table_with_no_size_given_is_two_by_two_however_sure_they_are() -> None:
    d, _ = run(size(None, None, "low"), size(None, None), "Put a table here")
    assert d.action == "point"
    assert d.explanation.startswith("Press the square in column 2, row 2")
    assert "add more rows or columns later" in d.explanation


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
