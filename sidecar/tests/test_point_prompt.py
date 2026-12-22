"""The words of an answer, cut to fit the bubble."""

from __future__ import annotations

import pytest

from isensei_sidecar.point.prompt import MAX_ANSWER, clean_answer

EN = "Press Format, then look at the list. " * 13  # 481 characters
AR = "اضغط على تنسيق، ثم انظر إلى القائمة. " * 13


def cut(text: str) -> str:
    out = clean_answer(text)
    assert len(out) <= MAX_ANSWER and out.endswith("…")
    return out


def test_a_short_answer_is_left_alone() -> None:
    assert clean_answer("Press Save.") == "Press Save."
    assert clean_answer(None) == ""


@pytest.mark.parametrize(
    ("start", "end"),
    [
        (EN, "Is it there?"),
        (EN, "Press “Save.”"),
        (AR, "هل ظهرت القائمة؟"),
        (AR, "اختر «حفظ.»"),
        (AR, "اجعل العرض 1.5 سم."),
    ],
)
def test_a_long_answer_is_cut_after_a_sentence(start: str, end: str) -> None:
    more = " Then 9 more words" if start is EN else " ثم اختر 9 كلمات أخرى"
    assert cut(start + end + more * 20) == f"{start}{end} …"


@pytest.mark.parametrize(
    ("start", "end"),
    [
        (EN, "Choose Save As... From the File menu"),
        (EN, "Pick a format, e.g. Number"),
        (EN, "Do this: 2. Press the button"),
        (AR, "اجعل العرض 1.5 سم ثم 2. اضغط على الزر"),
        (AR, "اختر حفظ باسم... من قائمة ملف"),
        (AR, "افتح القائمة، ثم اختر الخلايا"),
    ],
)
def test_other_dots_and_commas_do_not_end_a_sentence(start: str, end: str) -> None:
    assert cut(start + end + " word" * 40) == f"{start.strip()} …"


def test_a_warning_near_the_end_is_not_dropped_silently() -> None:
    text = (
        "Check the name first. " * 10
        + "Warning: this deletes the sheet for good "
        + "and more " * 60
    )
    assert warning in cut(text)
