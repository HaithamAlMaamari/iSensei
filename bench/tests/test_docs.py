"""Company docs search on the sample how-to pages (no models).

``pointing/docs/cases.toml`` says which passage answers each question. These tests run
the product's own search with the picker's search words played back from that file.
"""

from __future__ import annotations

import pytest

from isensei_bench import docs as db


@pytest.fixture(scope="module")
def cases() -> list[db.DocCase]:
    return db.load_cases()


@pytest.fixture(scope="module")
def outcomes(cases: list[db.DocCase]) -> list[db.DocOutcome]:
    docs = db.bench_docs()
    return [db.run_case(docs, c) for c in cases]


def test_every_expected_passage_exists(cases: list[db.DocCase]) -> None:
    assert db.check_expectations(cases, db.bench_docs()) == []
    kinds = {c.kind for c in cases}
    assert kinds == set(db.KINDS)
    assert {c.lang for c in cases if c.kind == "cross_language"} == {"ar"}


def test_right_passage_reaches_the_models(outcomes: list[db.DocOutcome]) -> None:
    for lang in ("en", "ar"):
        rows = [o for o in outcomes if o.case.lang == lang and o.case.expect]
        found = sum(o.found for o in rows)
        assert found / len(rows) >= 0.95, [o.case.id for o in rows if not o.found]


def test_pages_for_another_app_are_never_sent(outcomes: list[db.DocOutcome]) -> None:
    assert not any(o.wrong_app for o in outcomes)
    for o in outcomes:
        if o.case.kind == "wrong_app":
            assert all(s.startswith(f"{o.case.app}/") for s in o.sent), o.case.id


def test_at_most_four_passages_are_sent(outcomes: list[db.DocOutcome]) -> None:
    assert all(len(o.sent) <= 4 for o in outcomes)


def test_report_has_both_languages(outcomes: list[db.DocOutcome]) -> None:
    md = db.report(outcomes, outcomes)
    assert "| en | same_language |" in md and "| ar | cross_language |" in md
