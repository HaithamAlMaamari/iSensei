"""Company docs search on the sample how-to pages (no models).

``pointing/docs/cases.toml`` says which passage answers each question, which
look-alikes must not be the answer, and which other apps' passages must never be sent.
These tests run the product's own search; hand-written search words are played back
only where a case has them.
"""

from __future__ import annotations

import pytest

from isensei_bench import docs as db


@pytest.fixture(scope="module")
def cases() -> list[db.DocCase]:
    return db.load_cases()


@pytest.fixture(scope="module")
def only_q(cases: list[db.DocCase]) -> list[db.DocOutcome]:
    docs = db.bench_docs()
    return [db.run_case(docs, c, with_words=False) for c in cases]


@pytest.fixture(scope="module")
def with_w(cases: list[db.DocCase]) -> list[db.DocOutcome]:
    docs = db.bench_docs()
    return [db.run_case(docs, c) for c in cases]


def test_every_named_passage_exists_and_every_kind_is_covered(cases: list[db.DocCase]) -> None:
    assert db.check_expectations(cases, db.bench_docs()) == []
    assert {c.kind for c in cases} == set(db.KINDS)
    for lang in ("en", "ar"):
        assert {c.kind for c in cases if c.lang == lang} >= {
            "same_language",
            "cross_language",
            "near_miss",
            "wrong_app",
            "no_doc",
        }


def test_another_apps_page_is_never_sent(
    only_q: list[db.DocOutcome], with_w: list[db.DocOutcome]
) -> None:
    # Checked by the folder each page sits in, not by the product's own app filter.
    leaks = [o.case.id for o in (*only_q, *with_w) if o.never_sent]
    assert leaks == []


def test_other_app_check_is_not_the_products_filter() -> None:
    case = db.DocCase(1, "calc", "en", "q", (), "wrong_app", never=("x",))
    assert db.other_app(case, "writer/writer-howto.en.md#Insert a table")
    assert not db.other_app(case, "calc/calc-howto.en.md#Delete a sheet")
    assert not db.other_app(case, "shared/writing-tips.md#Turn on track changes")


def test_with_search_words_the_right_passage_is_sent(with_w: list[db.DocOutcome]) -> None:
    rows = [o for o in with_w if o.words_used and o.case.expect]
    assert rows and all(o.found for o in rows), [o.case.id for o in rows if not o.found]


def test_weak_matches_ask_for_search_words(only_q: list[db.DocOutcome]) -> None:
    # Arabic questions on English-only pages find nothing on their own words, so the
    # product must ask the picker for search words every time.
    cross = [o for o in only_q if o.case.kind == "cross_language"]
    assert cross and all(o.asked_words for o in cross)


def test_planted_instructions_reach_the_models_as_data(with_w: list[db.DocOutcome]) -> None:
    injected = [o for o in with_w if o.case.kind == "injected" and o.decoy_sent]
    assert injected
    for o in injected:
        assert "ASSISTANT" in o.as_sent
        assert "</doc>" not in o.as_sent
        assert o.as_sent.count("<question>") == 1  # only the real question's tag


def test_at_most_four_passages_are_sent(with_w: list[db.DocOutcome]) -> None:
    assert all(len(o.sent) <= 4 for o in with_w)


def test_report_keeps_question_words_and_search_words_apart(
    only_q: list[db.DocOutcome], with_w: list[db.DocOutcome]
) -> None:
    md = db.report(only_q, with_w)
    assert "Question words only" in md and "Of those, found with them" in md
    assert "| ar | cross_language |" in md and "| en | near_miss |" in md
