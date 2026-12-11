from __future__ import annotations

from pathlib import Path

from isensei_bench.match import candidate_at, name_matches, normalise, target_matches
from isensei_bench.model import Screen, Target


def t(**kw: object) -> Target:
    base: dict[str, object] = {
        "app": "x",
        "id": "t",
        "types": ("Button",),
        "names": {"en": ("Bold",), "ar": ("عريض",)},
    }
    base.update(kw)
    return Target(**base)  # type: ignore[arg-type]


def test_normalise_strips_shortcuts_accelerators_and_ellipses() -> None:
    assert normalise("Bold (Ctrl+B)") == "bold"
    assert normalise("~Save As...") == "save as"
    assert normalise("&File") == "file"
    assert normalise("Find & Replace…") == "find & replace"
    assert normalise("Open\tCtrl+O") == "open"
    assert normalise("  Font   Size ") == "font size"


def test_normalise_arabic() -> None:
    assert normalise("عَرِيض") == "عريض"  # diacritics
    assert normalise("إدراج") == normalise("ادراج")  # alef forms
    assert normalise("مستوى") == normalise("مستوي")  # alef maqsura
    assert normalise("‏حفظ‏") == "حفظ"  # direction marks
    assert normalise("تـــنسيق") == "تنسيق"  # tatweel


def test_prefix_names() -> None:
    assert name_matches("Zoom*", "Zoom & Pan")
    assert not name_matches("Zoom*", "Bold")
    assert not name_matches("Bold", "Bold Italic")


def test_target_matches_type_and_name_per_ui() -> None:
    target = t()
    assert target_matches(target, {"control_type": "Button", "name": "Bold"}, "en")
    assert target_matches(target, {"control_type": "Button", "name": "عريض"}, "ar")
    assert not target_matches(target, {"control_type": "Button", "name": "Bold"}, "ar")
    assert not target_matches(target, {"control_type": "MenuItem", "name": "Bold"}, "en")
    assert target_matches(target, {"control_type": "Button", "name": "", "ocr_text": "Bold"}, "en")


def test_containers_narrow_the_match() -> None:
    target = t(containers={"en": ("Formatting*",)})
    assert target_matches(
        target, {"control_type": "Button", "name": "Bold", "containers": ["Formatting"]}, "en"
    )
    assert not target_matches(
        target, {"control_type": "Button", "name": "Bold", "containers": ["Sidebar"]}, "en"
    )


def test_automation_id_first_then_names() -> None:
    target = t(automation_id="plusButton", names={"en": ("Plus",), "ar": ()})
    assert target_matches(
        target, {"control_type": "Button", "name": "زائد", "automation_id": "plusButton"}, "ar"
    )
    assert target_matches(target, {"control_type": "Button", "name": "Plus"}, "en")
    assert not target_matches(
        target, {"control_type": "Button", "name": "Minus", "automation_id": "minusButton"}, "en"
    )


def test_candidate_at_picks_smallest_box() -> None:
    screen = Screen(
        app="x",
        state="s",
        ui="en",
        path=Path("."),
        meta={},
        image_png=None,
        dump={
            "candidates": [
                {"id": 1, "rect": {"left": 0, "top": 0, "right": 100, "bottom": 100}},
                {"id": 2, "rect": {"left": 10, "top": 10, "right": 30, "bottom": 30}},
            ]
        },
    )
    assert (candidate_at(screen, 15, 15) or {})["id"] == 2
    assert (candidate_at(screen, 50, 50) or {})["id"] == 1
    assert candidate_at(screen, 200, 200) is None


def test_any_name_and_unnamed_patterns() -> None:
    assert name_matches("*", "")
    assert name_matches("*", "Layers")
    assert name_matches("", "")
    assert not name_matches("", "Name Box")
    assert not name_matches("Name Box", "")


def test_unnamed_target_needs_its_container() -> None:
    target = t(
        types=("ComboBox",),
        names={"en": ("Name Box", "")},
        containers={"en": ("Formula Tool Bar",)},
    )
    box = {"id": 1, "control_type": "ComboBox", "name": "", "containers": ["Formula Tool Bar"]}
    other = {"id": 2, "control_type": "ComboBox", "name": "", "containers": ["Formatting"]}
    assert target_matches(target, box, "en")
    assert not target_matches(target, other, "en")


def test_ocr_text_counts_only_for_unnamed_controls() -> None:
    target = t(names={"en": ("Replace All",)})
    named = {"id": 1, "control_type": "Button", "name": "Find All", "ocr_text": "Replace All"}
    unnamed = {"id": 2, "control_type": "Button", "name": "", "ocr_text": "Replace All"}
    assert not target_matches(target, named, "en")
    assert target_matches(target, unnamed, "en")


def test_section_limits_a_target_to_one_panel() -> None:
    cands = [
        {"id": 1, "control_type": "CheckBox", "name": "Character"},
        {"id": 2, "control_type": "Button", "name": "Increase"},
        {"id": 3, "control_type": "CheckBox", "name": "Alignment"},
        {"id": 4, "control_type": "Button", "name": "Increase"},
    ]
    screen = Screen(
        app="calc",
        state="s",
        ui="en",
        path=Path("."),
        meta={},
        dump={"candidates": cands},
        image_png=None,
    )
    target = t(names={"en": ("Increase",)}, section={"en": ("Character",)})
    assert target_matches(target, cands[1], "en", screen)
    assert not target_matches(target, cands[3], "en", screen)
    # without the screen (an old result on a changed capture) the section is not checked
    assert target_matches(target, cands[3], "en")
