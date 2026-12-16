"""The scorer, runner and reports, on synthetic screens with pointers of known quality."""

from __future__ import annotations

import asyncio
import json
from pathlib import Path
from typing import Any

from isensei_bench import report
from isensei_bench.export import export_wp4
from isensei_bench.load import TestSet
from isensei_bench.model import Case, Decision
from isensei_bench.pointers.fake import FirstMarkPointer, OraclePointer, RefusePointer
from isensei_bench.run import Selection, build_cases, read_results, run_cases, write_results
from isensei_bench.score import (
    checker_stats,
    outcome_of,
    solo_tallies,
    tally_by,
    targets_of,
    wilson,
)


def run(ts: TestSet, pointer: Any, sel: Selection | None = None) -> list[dict[str, Any]]:
    cases, _ = build_cases(ts, sel or Selection())
    return asyncio.run(run_cases(ts, pointer, cases))


def test_oracle_scores_everything_right(synth: TestSet) -> None:
    recs = run(synth, OraclePointer(synth))
    assert recs and not any(r["broken"] for r in recs)
    assert {outcome_of(synth, r) for r in recs} == {"right"}
    pt = report.pass_tallies(synth, recs)
    assert pt["en"].passes() and pt["ar"].passes()


def test_refusing_is_never_wrong(synth: TestSet) -> None:
    recs = run(synth, RefusePointer())
    outs = [outcome_of(synth, r) for r in recs]
    assert "wrong" not in outs
    none_items = sum(1 for r in recs if not r["targets"])
    assert outs.count("right") == none_items
    assert not report.pass_tallies(synth, recs)["en"].passes()


def test_pointing_at_the_wrong_mark_is_wrong(synth: TestSet) -> None:
    recs = run(synth, FirstMarkPointer())
    outs = [outcome_of(synth, r) for r in recs]
    assert outs.count("wrong") > outs.count("right")
    for r in recs:
        if not r["targets"]:
            assert outcome_of(synth, r) == "wrong"  # pointing when nothing answers it


def test_raw_point_is_mapped_to_the_control_under_it(synth: TestSet) -> None:
    cases, _ = build_cases(synth, Selection(ids=("calc.main.en.001",)))
    case = cases[0]
    bold = next(c for c in case.screen.candidates if c["name"] == "Bold")
    r = bold["rect"]

    class PointAt:
        name = "pt"

        def describe(self) -> dict[str, Any]:
            return {"pointer": "pt"}

        async def decide(self, case: Case) -> Decision:
            return Decision("point", point=((r["left"] + r["right"]) / 2, r["top"] + 2))

    recs = asyncio.run(run_cases(synth, PointAt(), cases))
    assert recs[0]["picked"]["name"] == "Bold"
    assert outcome_of(synth, recs[0]) == "right"


def test_errors_count_in_the_total_but_never_right(synth: TestSet) -> None:
    class Boom:
        name = "boom"

        def describe(self) -> dict[str, Any]:
            return {"pointer": "boom"}

        async def decide(self, case: Case) -> Decision:
            raise RuntimeError("network down")

    recs = run(synth, Boom(), Selection(apps=("calc",), states=("sort",), langs=("en",)))
    t = tally_by(synth, recs, lambda r: "all")["all"]
    assert t.counts["error"] == t.n > 0
    assert t.rate("right") == 0 and t.rate("wrong") == 0


def test_broken_items_are_skipped_not_scored(synth_dir: Path, synth: TestSet) -> None:
    from isensei_bench.load import load_testset

    ts = load_testset(screens_root=synth_dir)
    key = ("calc", "sort", "en")
    s = ts.screens[key]
    s.dump["candidates"] = [
        c for c in s.dump["candidates"] if "Sort Key 1" not in c.get("containers", [])
    ]
    recs = run(ts, OraclePointer(ts), Selection(states=("sort",), uis=("en",)))
    broken = [r for r in recs if r["broken"]]
    key1 = {"so_key1", "so_asc", "so_desc"}  # the Sort Key 1 group
    assert broken and all(key1 & set(r["targets"]) for r in broken)
    assert all(outcome_of(ts, r) == "broken" for r in broken)


def test_checker_stats_from_trace(synth: TestSet) -> None:
    cases, _ = build_cases(synth, Selection(ids=("calc.main.en.001", "calc.main.en.004")))

    class Pair:
        """Picker always picks mark 1; checker agrees only on the first case."""

        name = "pair"

        def describe(self) -> dict[str, Any]:
            return {"pointer": "pair", "roles": {"picker": "a", "checker": "b"}}

        async def decide(self, case: Case) -> Decision:
            first = case.item.id.endswith("001")
            bold = next(c["id"] for c in case.screen.candidates if c["name"] == "Bold")
            trace = [
                {"round": 1, "role": "picker", "model": "a", "pick": bold},
                {"round": 1, "role": "checker", "model": "b", "pick": bold if first else None},
            ]
            if first:
                return Decision("point", candidate_id=bold, trace=trace)
            return Decision("not_sure", trace=trace)

    recs = asyncio.run(run_cases(synth, Pair(), cases))
    st = checker_stats(synth, recs)
    # Case 001 (bold): picker right, kept. Case 004 (italic): picker wrong, caught.
    assert (st.cases, st.first_right, st.lost, st.first_wrong, st.caught) == (2, 1, 0, 1, 1)
    solo = solo_tallies(synth, recs)
    assert solo[("picker (a)", "en")].counts["wrong"] == 1


def test_wilson_interval() -> None:
    lo, hi = wilson(0, 200)
    assert lo == 0 and 0.018 < hi < 0.020
    lo, hi = wilson(180, 200)
    assert 0.85 < lo < 0.86 and 0.93 < hi < 0.94


def test_results_round_trip_and_reports(tmp_path: Path, synth: TestSet) -> None:
    recs = run(synth, OraclePointer(synth), Selection(apps=("calc",)))
    head = {"type": "run", "label": "oracle", "setup": {"pointer": "oracle"}}
    path = tmp_path / "r.jsonl"
    write_results(path, head, recs)
    head2, recs2 = read_results(path)
    assert head2["label"] == "oracle" and len(recs2) == len(recs)
    md = report.single(synth, head2, recs2)
    assert "**pass**" in md and "Synthetic screens" in md and "Wrong points (0)" in md
    cmp = report.compare(synth, [(head2, recs2), ({"label": "b"}, recs2)])
    assert cmp.count("**yes**") == 2


def test_export_for_wp4(tmp_path: Path, synth: TestSet) -> None:
    cases, _ = build_cases(synth, Selection(apps=("calc",), states=("sort",)))
    n = export_wp4(synth, cases, tmp_path)
    assert n == len(cases)
    obj = json.loads((tmp_path / f"{cases[0].id}.json").read_text(encoding="utf-8"))
    assert obj["snapshot"]["image"]["png_file"].endswith(".png")
    assert (tmp_path / obj["snapshot"]["image"]["png_file"]).is_file()
    assert obj["language"] in ("en", "ar")


def test_reworded_items_are_left_out(synth: TestSet) -> None:
    it = synth.items[0]
    rec = {"item": it.id, "question": it.question, "targets": ["old_target"]}
    assert targets_of(synth, rec) == it.targets
    rec["question"] = "an older wording"
    assert targets_of(synth, rec) is None
    rec["item"] = "gone.item"
    assert targets_of(synth, rec) == ("old_target",)


def test_runner_warms_each_screen_before_the_rest(synth: TestSet) -> None:
    # The first case on a screen must finish (and so write the prompt cache) before
    # the other cases on that screen start; records keep the original order.
    cases, _ = build_cases(synth, Selection())
    events: list[tuple[str, str, str]] = []

    class Logger:
        name = "logger"

        def describe(self) -> dict[str, Any]:
            return {"pointer": self.name}

        async def decide(self, case: Case) -> Decision:
            events.append(("start", case.screen.key, case.id))
            await asyncio.sleep(0)
            events.append(("end", case.screen.key, case.id))
            return Decision("not_sure")

    recs = asyncio.run(run_cases(synth, Logger(), cases))
    assert [r["case"] for r in recs] == [c.id for c in cases]
    seen: set[str] = set()
    for i, (kind, screen, case_id) in enumerate(events):
        if kind == "start" and screen not in seen:
            seen.add(screen)
            assert events[i + 1] == ("end", screen, case_id)  # ran alone
    assert len(seen) > 1
    starts = [s for k, s, _ in events if k == "start"]
    runs = [s for i, s in enumerate(starts) if i == 0 or s != starts[i - 1]]
    assert len(runs) == len(set(runs))  # one screen at a time, never interleaved
