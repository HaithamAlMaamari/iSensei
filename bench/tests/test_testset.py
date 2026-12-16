"""The committed test set is well formed and big enough to measure the pass bar."""

from __future__ import annotations

from collections import Counter
from pathlib import Path

import pytest

from isensei_bench.load import DataError, TestSet, load_items
from isensei_bench.validate import validate


def test_validates_without_errors(real: TestSet) -> None:
    f = validate(real)
    assert f.errors == []


def test_pass_bar_apps_have_enough_questions_per_language(real: TestSet) -> None:
    # Calc alone (v0.1), and the four apps added in v0.1.2 together: about 300 per
    # language, enough for "under 2% wrong" to mean something.
    assert real.demo_apps == {"calc", "paint", "calculator", "settings", "writer"}
    per_lang = Counter(i.lang for i in real.items if i.app == "calc")
    assert per_lang["en"] >= 200
    assert per_lang["ar"] >= 200
    more = Counter(i.lang for i in real.items if i.app in real.demo_apps - {"calc"})
    assert more["en"] >= 300
    assert more["ar"] >= 300


def test_about_15_percent_have_no_answer_on_screen(real: TestSet) -> None:
    for lang in ("en", "ar"):
        items = [i for i in real.items if i.app == "calc" and i.lang == lang]
        share = sum(i.expects_none for i in items) / len(items)
        assert 0.10 <= share <= 0.20, (lang, share)


def test_every_language_and_kind_is_covered(real: TestSet) -> None:
    kinds = Counter((i.lang, i.kind) for i in real.items if i.app == "calc")
    for lang in ("en", "ar"):
        for kind in ("direct", "task", "first_step", "none"):
            assert kinds[(lang, kind)] >= 10, (lang, kind)


def test_sanity_apps_present(real: TestSet) -> None:
    assert {"notepad", "paint", "calculator"} <= set(real.apps)


def test_arabic_questions_also_run_on_english_ui(real: TestSet) -> None:
    # Arabic questions always run on the English UI too (many Arabic speakers use
    # English software). Windows apps tested on English Windows only have that UI.
    ar = [i for i in real.items if i.lang == "ar"]
    assert all("en" in i.ui and set(i.ui) <= {"ar", "en"} for i in ar)
    assert all(set(i.ui) == {"ar", "en"} for i in ar if i.app in ("calc", "writer"))
    assert all(i.ui == ("en",) for i in real.items if i.lang == "en")


def test_items_cannot_carry_coordinates(tmp_path: Path) -> None:
    d = tmp_path / "items" / "calc"
    d.mkdir(parents=True)
    (d / "main.en.toml").write_text(
        'app = "calc"\nstate = "main"\nlang = "en"\n[[items]]\nid = "a"\nq = "Bold?"\n'
        'targets = ["bold"]\nx = 10\n',
        encoding="utf-8",
    )
    with pytest.raises(DataError, match="unknown field"):
        load_items(d / "main.en.toml")
