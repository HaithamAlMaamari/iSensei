"""The words of an answer, cut to fit the bubble."""

from __future__ import annotations

from isensei_sidecar.point.prompt import MAX_ANSWER, clean_answer


def test_a_long_answer_ends_at_a_whole_sentence() -> None:
    assert clean_answer("Press Save.") == "Press Save."
    first = "Press Format. " * 40
    assert (
        clean_answer(first + "Then choose the third entry in the list that opens.") == first.strip()
    )
    arabic = clean_answer("اضغط على تنسيق ثم اختر الخلايا. " * 25)
    assert arabic.endswith("الخلايا.") and len(arabic) <= MAX_ANSWER


def test_a_list_number_does_not_end_a_sentence() -> None:
    steps = "Open the menu. " * 38 + "2. " + "word " * 40
    assert clean_answer(steps).endswith("Open the menu.")


def test_one_endless_sentence_ends_at_a_word() -> None:
    endless = clean_answer("word " * 200)
    assert endless.endswith("word…") and len(endless) <= MAX_ANSWER
    assert clean_answer(None) == ""
