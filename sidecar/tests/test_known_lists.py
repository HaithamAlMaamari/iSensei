"""Lists whose entries the app doesn't tell while they are closed."""

import json
from typing import Any

import pytest

from isensei_sidecar.point.prompt import ENTRIES_TEXT, boxes_text
from isensei_sidecar.point.types import Snapshot


def boxes(module: str = "writer", **change: Any) -> str:
    rect = {"left": 0, "top": 0, "right": 150, "bottom": 20}
    margins = {
        "id": 3,
        "control_type": "Edit",
        "name": "Margins:",
        "value": "Normal (2 cm)",
        "rect": rect,
    }
    snap = Snapshot.from_json(
        {
            "status": "ok",
            "window": {"rect": rect, "module": module},
            "candidates": [margins | change],
        }
    )
    return boxes_text(snap.candidates)


@pytest.mark.parametrize(
    ("name", "value", "some", "count"),
    [
        ("Margins:", "Normal (2 cm)", "Wide", 8),
        ("Margins:", "Mirrored", "Narrow", 8),
        ("الهوامش:", "اعتيادية (2 سم)", "عريضة", 8),
    ],
)
def test_both_models_are_told_what_writers_margins_list_holds(
    name: str, value: str, some: str, count: int
) -> None:
    text = boxes(name=name, value=value).splitlines()
    box = json.loads(text[2])
    assert box["type"] == "ComboBox"
    assert value in box["entries"] and some in box["entries"]
    assert len(box["entries"]) == count
    assert text[-2:] == ["</boxes>", ENTRIES_TEXT]


@pytest.mark.parametrize(
    "change",
    [
        {"module": "calc"},
        {"module": ""},
        {"value": 'Normal (0.79")'},  # another unit: the names may differ too
        {"value": None},
        {"value": "Normal (2 cm)", "masked": True},
        {"control_type": "Text"},
        {"name": "Margins"},
    ],
)
def test_nothing_is_said_about_a_list_that_isnt_known_for_sure(change: dict[str, Any]) -> None:
    text = boxes(**change)
    assert "entries" not in text
    assert text.endswith("</boxes>")
