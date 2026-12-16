"""Markdown reports: one run in detail, or several runs side by side."""

from __future__ import annotations

from collections.abc import Iterable
from typing import Any

from isensei_bench.load import TestSet
from isensei_bench.model import LANGS
from isensei_bench.score import (
    PASS_RIGHT,
    PASS_WRONG,
    Tally,
    checker_stats,
    outcome_of,
    solo_tallies,
    tally_by,
    targets_of,
)

LANG_NAMES = {"en": "English", "ar": "Arabic"}


def pct(x: float) -> str:
    return f"{100 * x:.1f}%"


def _row(label: str, t: Tally) -> str:
    lo_w, hi_w = t.interval("wrong")
    lo_r, _ = t.interval("right")
    return (
        f"| {label} | {t.n} | {pct(t.rate('right'))} | {pct(t.rate('wrong'))} | "
        f"{pct(t.rate('refused'))} | {t.counts.get('error', 0)} | {pct(lo_r)} | {pct(hi_w)} |"
    )


_HEAD = (
    "| | cases | right | wrong | refused | errors | right, 95% low | wrong, 95% high |\n"
    "|---|---:|---:|---:|---:|---:|---:|---:|"
)


def _table(title: str, tallies: dict[Any, Tally], fmt: Any = str) -> list[str]:
    if not tallies:
        return []
    out = [f"### {title}", "", _HEAD]
    for k in sorted(tallies, key=str):
        out.append(_row(fmt(k), tallies[k]))
    return [*out, ""]


def _cand(c: dict[str, Any] | None) -> str:
    if not c:
        return "nothing"
    return f'#{c.get("id")} {c.get("control_type", "?")} "{c.get("name", "")}"'


def _setup_line(head: dict[str, Any]) -> str:
    setup = head.get("setup") or {}
    roles = setup.get("roles") or {}
    bits = [str(setup.get("pointer", "?"))]
    bits += [f"{r}={m}" for r, m in roles.items()]
    return ", ".join(bits)


def pass_tallies(ts: TestSet, records: list[dict[str, Any]]) -> dict[str, Tally]:
    demo = [r for r in records if r["app"] in ts.demo_apps]
    return tally_by(ts, demo, lambda r: r["lang"])


def single(ts: TestSet, head: dict[str, Any], records: list[dict[str, Any]]) -> str:
    out: list[str] = []
    label = head.get("label") or "run"
    out += [f"# Pointing test: {label}", ""]
    out.append(f"- Setup: {_setup_line(head)}")
    out.append(f"- Started: {head.get('started', '?')}, commit {head.get('commit') or '?'}")
    broken = [r for r in records if r.get("broken")]
    stale = [r for r in records if not r.get("broken") and targets_of(ts, r) is None]
    synthetic = any(r.get("synthetic") for r in records)
    line = (
        f"- Cases: {len(records) - len(broken) - len(stale)} scored, "
        f"{len(broken)} broken (target not on screen)"
    )
    if stale:
        line += f", {len(stale)} left out (question reworded since)"
    out.append(line)
    if synthetic:
        out.append("- **Synthetic screens: this run checks the bench, not a model.**")
    out.append("")

    in_run = {r["app"] for r in records} & ts.demo_apps
    demo_names = ", ".join(ts.apps.get(a, a) for a in sorted(in_run)) or "none"
    out += [
        f"## Pass bar ({demo_names}): "
        f"right at least {pct(PASS_RIGHT)}, wrong under {pct(PASS_WRONG)}",
        "",
        "| question language | cases | right | wrong | refused | result |",
        "|---|---:|---:|---:|---:|---|",
    ]
    pt = pass_tallies(ts, records)
    for lang in LANGS:
        t = pt.get(lang)
        if t is None or t.n == 0:
            out.append(f"| {LANG_NAMES[lang]} | 0 | | | | not run |")
            continue
        verdict = "**pass**" if t.passes() else "fail"
        out.append(
            f"| {LANG_NAMES[lang]} | {t.n} | {pct(t.rate('right'))} | {pct(t.rate('wrong'))} | "
            f"{pct(t.rate('refused'))} | {verdict} |"
        )
    out += [
        "",
        "A refusal (none, not sure, can't see) is never wrong. With about 200 cases, 2% is 4 wrong "
        "points, so the 95% columns below show how sure each number is.",
        "",
    ]

    out += ["## Breakdown", ""]
    out += _table(
        "By app and question language",
        tally_by(ts, records, lambda r: (r["app"], r["lang"])),
        lambda k: f"{ts.apps.get(k[0], k[0])}, {LANG_NAMES[k[1]]}",
    )
    out += _table(
        "By question language and UI language",
        tally_by(ts, records, lambda r: (r["lang"], r["ui"])),
        lambda k: f"asked in {LANG_NAMES[k[0]]}, UI in {LANG_NAMES[k[1]]}",
    )
    out += _table(
        "By kind of question",
        tally_by(ts, records, lambda r: (r["kind"], r["lang"])),
        lambda k: f"{k[0]}, {LANG_NAMES[k[1]]}",
    )
    out += _table("By screen", tally_by(ts, records, lambda r: r["screen"]))

    solo = solo_tallies(ts, records)
    if solo:
        out += _table(
            "Each model alone (its own first pick, from the trace)",
            solo,
            lambda k: f"{k[0]}, {LANG_NAMES.get(k[1], k[1])}",
        )
    cs = checker_stats(ts, records)
    if cs.cases:
        out += [
            "### What the second model changed",
            "",
            f"- Picker wrong on its own: {cs.first_wrong} cases; the final answer avoided "
            f"{cs.caught} of them "
            f"({pct(cs.caught / cs.first_wrong) if cs.first_wrong else 'n/a'}).",
            f"- Picker right on its own: {cs.first_right} cases; the final answer lost "
            f"{cs.lost} of them ({pct(cs.lost / cs.first_right) if cs.first_right else 'n/a'}).",
            "",
        ]

    all_t = tally_by(ts, records, lambda r: "all")
    if "all" in all_t:
        t = all_t["all"]
        per = max(1, t.n)
        out += [
            "## Speed and tokens",
            "",
            f"- Latency: median {t.percentile(0.5)} ms, 95th percentile {t.percentile(0.95)} ms",
            f"- Tokens per case: {t.input_tokens // per} in, {t.output_tokens // per} out",
            f"- Prompt cache per case: {t.cache_read_tokens // per} of the input read from "
            f"the cache, {t.cache_write_tokens // per} written to it",
            "",
        ]

    wrong = [r for r in records if outcome_of(ts, r) == "wrong"]
    out += [f"## Wrong points ({len(wrong)})", ""]
    for r in wrong:
        expected = ", ".join(targets_of(ts, r) or ()) or "none on this screen"
        out.append(
            f"- `{r['case']}` {r['question']}  \n"
            f"  pointed at {_cand(r.get('picked'))}; expected {expected}"
        )
    out.append("")

    refused = [r for r in records if outcome_of(ts, r) == "refused"]
    out += [f"## Refused although a right control was on screen ({len(refused)})", ""]
    for r in refused[:40]:
        out.append(
            f"- `{r['case']}` {r['question']} (expected {', '.join(targets_of(ts, r) or ())})"
        )
    if len(refused) > 40:
        out.append(f"- ... {len(refused) - 40} more")
    out.append("")

    errors = [r for r in records if outcome_of(ts, r) == "error"]
    if errors:
        out += [f"## Errors ({len(errors)})", ""]
        for r in errors[:20]:
            out.append(f"- `{r['case']}` {r['decision'].get('error', '')}")
        out.append("")

    if broken:
        out += [f"## Broken items ({len(broken)}): fix the target catalogue, then re-run these", ""]
        for r in broken[:60]:
            out.append(
                f"- `{r['case']}` targets {', '.join(r['targets'])} not found on {r['screen']}"
            )
        out.append("")

    risky = [r for r in records if r.get("risk") and outcome_of(ts, r) == "right"]
    if risky:
        flagged = sum(1 for r in risky if r["decision"].get("risk"))
        out += [
            "## Risky steps",
            "",
            f"- Flagged {flagged} of {len(risky)} risky steps it pointed at.",
            "",
        ]
    return "\n".join(out)


def compare(ts: TestSet, runs: Iterable[tuple[dict[str, Any], list[dict[str, Any]]]]) -> str:
    out = [
        "# Pointing test: comparison",
        "",
        f"Pass bar on the pass-bar apps: right at least {pct(PASS_RIGHT)} "
        f"and wrong under {pct(PASS_WRONG)} "
        "in each question language.",
        "",
        "| run | setup | English right / wrong / refused | Arabic right / wrong / refused | pass | "
        "median ms | tokens per case | picker wrong caught | picker right lost |",
        "|---|---|---|---|---|---:|---:|---:|---:|",
    ]
    for head, records in runs:
        pt = pass_tallies(ts, records)
        cells = []
        passes = []
        for lang in LANGS:
            t = pt.get(lang)
            if t is None or t.n == 0:
                cells.append("not run")
                passes.append(False)
            else:
                cells.append(
                    f"{pct(t.rate('right'))} / {pct(t.rate('wrong'))} / {pct(t.rate('refused'))}"
                )
                passes.append(t.passes())
        all_t = tally_by(ts, records, lambda r: "all").get("all", Tally())
        per = max(1, all_t.n)
        cs = checker_stats(ts, records)
        caught = f"{cs.caught}/{cs.first_wrong}" if cs.cases else "-"
        lost = f"{cs.lost}/{cs.first_right}" if cs.cases else "-"
        out.append(
            f"| {head.get('label', '?')} | {_setup_line(head)} | {cells[0]} | {cells[1]} | "
            f"{'**yes**' if all(passes) else 'no'} | {all_t.percentile(0.5)} | "
            f"{(all_t.input_tokens + all_t.output_tokens) // per} | {caught} | {lost} |"
        )
    out.append("")
    return "\n".join(out)
