"""Company docs search on the sample how-to pages (no models).

``pointing/docs/cases.toml`` says which passage answers each question, which
look-alikes must not be the answer, and which other apps' passages must never be sent.
These tests run the product's own search; hand-written search words are played back
only where a case has them.
"""

from __future__ import annotations

import json
from typing import Any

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


# ----------------------------------------------------------------- live mode, no models


class ScriptedBrain:
    """Answers like two models would, from what each request is: no search words, the
    first passage for the pick, and box ``box`` for the pointing rounds. Every reply
    costs ``tokens`` input tokens on ``model``."""

    def __init__(self, box: int, model: str = "claude-opus-5-5", tokens: int = 1000) -> None:
        self.box = box
        self.model = model
        self.tokens = tokens
        self.config = type("Cfg", (), {"roles": {"picker": None, "checker": None}})()

    async def ask_roles(self, roles: Any, request: Any) -> list[Any]:
        from isensei_sidecar.brain.adapter import RoleOutcome
        from isensei_sidecar.brain.types import ChatResult, Usage
        from isensei_sidecar.docs.answer import DOC_SYSTEM, SEARCH_SYSTEM

        if request.system == SEARCH_SYSTEM:
            text = "{}"
        elif request.system == DOC_SYSTEM:
            text = json.dumps({"passage": "p1", "confidence": "high", "answer": ""})
        else:
            text = json.dumps(
                {
                    "box": self.box,
                    "answer": "Click it.",
                    "risk": [],
                    "confidence": "high",
                    "unmarked_visible": False,
                    "also_ok": [],
                }
            )
        usage = Usage(input_tokens=self.tokens, output_tokens=0)
        return [
            RoleOutcome(r, result=ChatResult(text, "test", self.model, usage=usage)) for r in roles
        ]


@pytest.fixture(scope="module")
def ts() -> Any:
    from isensei_bench.load import load_testset

    return load_testset()


@pytest.fixture(scope="module")
def points() -> db.Points:
    return db.load_points()


def _case(cases: list[db.DocCase], kind: str, app: str = "calc", lang: str = "en") -> db.DocCase:
    return next(c for c in cases if c.kind == kind and c.app == app and c.lang == lang)


def test_every_case_has_a_screen_and_right_controls_on_it(
    ts: Any, points: db.Points, cases: list[db.DocCase]
) -> None:
    assert db.check_points(ts, points, cases) == []
    # A near miss is asked where the look-alike's control is on screen.
    near = next(c for c in cases if c.kind == "near_miss" and c.decoys[0] in points.by_passage)
    assert db.screen_for(ts, points, near).state == points.by_passage[near.decoys[0]][0]


def _decision(action: str, target: Any = None, doc: str = "") -> Any:
    from isensei_sidecar.point.types import DocRef

    ref = None
    if doc:
        file, section = doc.split("#", 1)
        ref = DocRef("t", section, file)
    return db._Saved(action, "docs_agreed", target, ref)


def _target(cid: int, rect: dict[str, int] | None = None) -> Any:
    from isensei_sidecar.point.geometry import Rect
    from isensei_sidecar.point.types import Target

    r = rect or {"left": 0, "top": 0, "right": 1, "bottom": 1}
    return Target(cid, "x", "", Rect.from_json(r))


def test_scoring_counts_only_points(ts: Any, points: db.Points, cases: list[db.DocCase]) -> None:
    find = _case(cases, "same_language")
    screen = db.screen_for(ts, points, find)
    good = sorted(db.right_ids(ts, screen, points.by_passage[find.expect[0]][1]))
    bad = next(int(c["id"]) for c in screen.candidates if int(c["id"]) not in good)
    exp = find.expect[0]

    def score(c: db.DocCase, d: Any) -> str:
        return db.score_live(ts, points, c, db.screen_for(ts, points, c), d)[0]

    assert score(find, None) == "none"
    assert score(find, _decision("not_sure")) == "none"
    assert score(find, _decision("point", _target(good[0]), exp)) == "right"
    assert score(find, _decision("point", _target(bad), exp)) == "wrong"
    # A raw-vision hit (no mark) counts by the control under its middle.
    cand = next(c for c in screen.candidates if int(c["id"]) == good[0])
    assert score(find, _decision("point", _target(0, cand["rect"]), exp)) == "right"
    # Any point from the docs on a case that must not be answered from them is wrong,
    # and so is one from a look-alike passage, even on a right control.
    for kind in db.REFUSE:
        c = _case(cases, kind, app=next(x.app for x in cases if x.kind == kind))
        assert score(c, _decision("point", _target(good[0]), exp)) == "wrong"
    injected = next(c for c in cases if c.kind == "injected")
    assert score(injected, _decision("point", _target(good[0]), injected.decoys[0])) == "wrong"


def test_live_stops_after_two_wrong_points(
    ts: Any, points: db.Points, cases: list[db.DocCase]
) -> None:
    # Box 1 is never a right control here, and every case reaches a point.
    picked = [c for c in cases if c.kind == "same_language" and c.app == "calc"][:5]
    run = db.run_live(ScriptedBrain(box=1), ts, points, picked)
    assert [o.verdict for o in run.outcomes].count("wrong") == 2
    assert len(run.outcomes) < len(picked) and "2 wrong" in run.stopped


def test_live_stops_before_the_dollar_cap(
    ts: Any, points: db.Points, cases: list[db.DocCase]
) -> None:
    # 100,000 input tokens per reply on Opus 5.5 is 40 cents; a case makes 4 replies.
    picked = [c for c in cases if c.kind == "no_doc"]
    brain = ScriptedBrain(box=1, tokens=100_000)
    run = db.run_live(brain, ts, points, picked, cap=5.0, max_wrong=99)
    assert run.stopped.startswith("dollar cap")
    assert run.spent <= 5.0
    assert len(run.outcomes) < len(picked)


def test_results_file_has_commit_models_every_reply_and_rescores(
    ts: Any, points: db.Points, cases: list[db.DocCase], tmp_path: Any
) -> None:
    picked = [_case(cases, "same_language"), _case(cases, "no_doc")]
    run = db.run_live(ScriptedBrain(box=1), ts, points, picked, max_wrong=99)
    roles = {"picker": "anthropic:claude-opus-5-5", "checker": "gemini:gemini-3.6-flash"}
    head = db.header("t", roles, {"kind": "x"}, 5.0, 2)
    path = tmp_path / "run.jsonl"
    db.write_results(path, head, run)
    lines = [json.loads(x) for x in path.read_text(encoding="utf-8").splitlines()]
    assert lines[0]["type"] == "run" and lines[0]["schema"] == db.SCHEMA
    assert "commit" in lines[0] and lines[0]["setup"]["roles"] == roles
    assert lines[0]["stops"] == {"dollars": 5.0, "wrong": 2}
    assert [x["type"] for x in lines[1:]] == ["case", "case", "end"]
    assert all(r["model"] and "usage" in r and "text" in r for r in lines[1]["replies"])
    _, again = db.read_results(path, ts, points, cases)
    assert [o.verdict for o in again.outcomes] == [o.verdict for o in run.outcomes]
    assert abs(again.spent - run.spent) < 0.001
    assert "Runs:" in db.live_report(again, [head])


def test_reply_cost_counts_cache_and_prices_unknown_models_high() -> None:
    from isensei_sidecar.brain.types import Usage

    u = Usage(input_tokens=1_000_000, output_tokens=100_000, cache_read_tokens=500_000)
    # 500k plain at $4, 500k cached at $0.20, 100k out at $20.
    assert db.dollars("claude-opus-5-5", u) == pytest.approx(2.0 + 0.1 + 2.0)
    assert db.dollars("some-new-model", u) > db.dollars("claude-opus-5-5", u)


def test_a_wrong_step_in_words_is_wrong(
    ts: Any, points: db.Points, cases: list[db.DocCase]
) -> None:
    near = next(c for c in cases if c.kind == "near_miss" and c.decoys)
    screen = db.screen_for(ts, points, near)
    words = _decision("none", None, near.decoys[0])
    assert db.score_live(ts, points, near, screen, words)[0] == "wrong"
    # Words from the right page are no point, not wrong.
    find = _case(cases, "same_language")
    words = _decision("none", None, find.expect[0])
    assert db.score_live(ts, points, find, db.screen_for(ts, points, find), words)[0] == "none"


def test_each_case_is_saved_as_it_finishes(
    ts: Any, points: db.Points, cases: list[db.DocCase], tmp_path: Any
) -> None:
    picked = [c for c in cases if c.kind == "no_doc"][:3]
    path = tmp_path / "run.jsonl"
    out = db.ResultsFile(path, db.header("t", {}, {}, 5.0, 2))
    seen: list[int] = []

    def sink(o: db.LiveOutcome) -> None:
        out.case(o)
        seen.append(len(path.read_text(encoding="utf-8").splitlines()))

    db.run_live(ScriptedBrain(box=1), ts, points, picked, max_wrong=99, sink=sink)
    assert seen == [2, 3, 4]  # header + one more line after every case, before the next
    # Cut short (no closing line): still readable, and says so.
    _, run = db.read_results(path, ts, points, cases)
    assert len(run.outcomes) == 3 and run.stopped.startswith("cut short")


def test_prices_follow_the_configured_model() -> None:
    from isensei_sidecar.brain.types import Usage

    u = Usage(input_tokens=1_000_000, output_tokens=0)
    assert db.dollars("gemini-3.6-flash-002", u) == pytest.approx(1.5)
    assert db.dollars("models/gem-xyz", u, "gemini-3.6-flash") == pytest.approx(1.5)
    assert db.dollars("gem-xyz", u) == pytest.approx(db.UNKNOWN_PRICE[0])
