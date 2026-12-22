"""Arrival bench: did the person only want to get to this field?

When a guide reaches a field the person hasn't typed in, the product asks both models, in
text only, whether getting there was all they wanted. ``pointing/guide/fields.toml`` holds
goals for fields on the captured screens, with the answer for each: ``there`` (say "You're
there") or ``on`` (point at the field and go on). The step before it, where both models
point at the field, is played back, so only this one question is paid for.

A false "you're there" ends a guide too early, so it counts as wrong. A place that is not
recognised is only missed: the product then points at the field, as it does today.
"""

from __future__ import annotations

import asyncio
import json
import tomllib
from collections.abc import Callable, Iterable
from dataclasses import dataclass, field, replace
from pathlib import Path
from typing import Any

from isensei_sidecar.point import PointRequest, decide

from isensei_bench.docs import Meter
from isensei_bench.guide import SavedRounds
from isensei_bench.load import DATA_DIR, DataError, TestSet
from isensei_bench.model import LANGS, Case, Item, Lang, Screen
from isensei_bench.pointers.wp4 import snapshot_json

FIELDS = DATA_DIR / "guide" / "fields.toml"
SCHEMA = "isensei.bench.arrival.results/1"
CAP_DOLLARS = 1.80
FIRST_CENTS = 2.0  # rough price of a question before any has run
MAX_FALSE = 1  # of the goals that go on
MIN_FOUND = 0.9  # of the places
WANTS = ("there", "on")


@dataclass(frozen=True)
class FieldCase:
    id: str
    lang: Lang
    screen: Screen
    box: int  # the field the guide has reached
    goal: str
    steps: tuple[dict[str, Any], ...]
    want: str  # "" until it has been ruled


@dataclass
class Outcome:
    case: FieldCase
    said: str  # there, on or error
    dollars: float
    decision: dict[str, Any]

    @property
    def verdict(self) -> str:
        if self.said == "error":
            return "error"
        if self.said == self.case.want:
            return "right"
        return "wrong" if self.said == "there" else "missed"

    def to_json(self) -> dict[str, Any]:
        return {
            "type": "case",
            "id": self.case.id,
            "question": self.case.goal,
            "want": self.case.want,
            "said": self.said,
            "verdict": self.verdict,
            "dollars": round(self.dollars, 5),
            "decision": self.decision,
        }


@dataclass
class Run:
    outcomes: list[Outcome] = field(default_factory=list)
    spent: float = 0.0
    stopped: str = ""


def _step(text: str) -> dict[str, Any]:
    """``Edit* Find:`` is a field the person typed in, ``Button Save`` a press."""
    kind, _, name = text.partition(" ")
    return {"name": name, "control_type": kind.rstrip("*"), "typed": kind.endswith("*")}


def load_cases(ts: TestSet, path: Path | None = None) -> list[FieldCase]:
    """Two cases for each entry, one per language, each on a screen in its own language
    where the entry has one."""
    path = path or FIELDS
    out: list[FieldCase] = []
    seen: set[str] = set()
    for raw in tomllib.loads(path.read_text(encoding="utf-8")).get("field") or []:
        where = f"{path.name}: {raw.get('id')}"
        try:
            if raw["id"] in seen:
                raise DataError(f"{where}: used twice")
            seen.add(raw["id"])
            app, state = raw["screen"].split("/")
            for lang in LANGS:
                ui: Lang = lang if lang in raw["name"] else "en"
                name = raw["name"][ui]
                screen = ts.screens.get((app, state, ui))
                if screen is None:
                    raise DataError(f"{where}: no screen {app}/{state}.{ui}")
                boxes = [
                    int(c["id"])
                    for c in screen.candidates
                    if c["control_type"] == raw["type"] and c["name"].strip() == name
                ]
                if not boxes:
                    raise DataError(f"{where}: {name!r} is not on {screen.key}")
                want = raw.get("want", {}).get(lang, "")
                if want and want not in WANTS:
                    raise DataError(f"{where}: want is {' or '.join(WANTS)}")
                steps = tuple(_step(s) for s in raw["steps"][ui])
                goal = raw["goal"][lang]
                out.append(
                    FieldCase(f"{raw['id']}.{lang}", lang, screen, boxes[0], goal, steps, want)
                )
        except (KeyError, TypeError, ValueError) as exc:
            raise DataError(f"{where}: missing or bad field {exc}") from None
    return out


def request_json(case: FieldCase) -> dict[str, Any]:
    """Without the picture: the question is text only, and the step before it is saved."""
    screen = replace(case.screen, image_png=None)
    item = Item(case.id, screen.app, screen.state, case.lang, case.goal, (), "task", ())
    return {
        "question": case.goal,
        "language": case.lang,
        "snapshot": snapshot_json(Case(item, screen)),
        "guide": {"steps": list(case.steps)},
    }


def reached(case: FieldCase) -> dict[str, Any]:
    """The saved step before the question: both models point at the field."""
    pick = {"box": case.box, "confidence": "high", "error": None, "model": "saved", "latency_ms": 0}
    return {"rounds": [{"picks": [{"role": r, **pick} for r in ("picker", "checker")]}]}


def said(decision: dict[str, Any]) -> str:
    rounds = decision.get("rounds") or []
    if not rounds or rounds[-1]["kind"] != "arrival":
        return "error"  # the question was never asked
    if any(p["error"] and p["error"] != "timeout" for p in rounds[-1]["picks"]):
        return "error"
    return "there" if decision.get("done") else "on"


def run_live(
    brain: Any,
    cases: list[FieldCase],
    cap: float = CAP_DOLLARS,
    sink: Callable[[Outcome], None] | None = None,
    earlier: Iterable[Outcome] = (),
) -> Run:
    """Asks every case once. Stops before the spend could pass ``cap``, and as soon as there
    are more false "you're there" than the test allows, counting those of ``earlier``."""
    if any(not c.want for c in cases):
        raise DataError("some fields have no answer to score against yet")
    saved = SavedRounds(brain, {c.id: reached(c) for c in cases})
    meter, run = Meter(saved), Run()
    wrong_before = sum(o.verdict == "wrong" for o in earlier)
    if wrong_before > MAX_FALSE:
        run.stopped = f"{wrong_before} times it said there too early"
        return run

    async def go() -> None:
        dearest, false = FIRST_CENTS / 100, wrong_before
        for case in cases:
            if meter.spent + dearest > cap:
                run.stopped = f"dollar cap: ${meter.spent:.2f} spent of ${cap:.2f}"
                return
            saved.begin(case.id)
            before = meter.spent
            try:
                d = await decide(meter, PointRequest.from_json(request_json(case)))
                decision = d.to_json()
            except Exception as exc:  # noqa: BLE001 - one broken case must not lose the run
                decision = {"action": "error", "reason": f"crashed: {type(exc).__name__}"}
            o = Outcome(case, said(decision), meter.spent - before, decision)
            run.outcomes.append(o)
            if sink:
                sink(o)
            dearest = max(dearest, o.dollars)
            false += o.verdict == "wrong"
            if false > MAX_FALSE:
                run.stopped = f"{false} times it said there too early"
                return

    try:
        asyncio.run(go())
    except KeyboardInterrupt:
        run.stopped = "interrupted"
    run.spent = meter.spent
    return run


def read_results(path: Path, cases: Iterable[FieldCase]) -> tuple[dict[str, Any], list[Outcome]]:
    """A saved run, scored against the answers as they are now."""
    now = {c.id: c for c in cases}
    head: dict[str, Any] = {}
    out: list[Outcome] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        try:
            obj = json.loads(line)
        except json.JSONDecodeError:
            break  # cut off by a crash
        if obj.get("type") == "run":
            head = obj
            continue
        case = now.get(obj.get("id", ""))
        if case is not None and obj["question"] == case.goal:
            out.append(Outcome(case, said(obj["decision"]), obj["dollars"], obj["decision"]))
    if head.get("schema") != SCHEMA:
        raise DataError(f"{path}: not an arrival results file")
    return head, out


def answered(outcomes: Iterable[Outcome]) -> list[Outcome]:
    """The first real answer to each question. One that failed is asked again when a run goes
    on; an answer never is."""
    out: dict[str, Outcome] = {}
    for o in outcomes:
        if o.verdict != "error":
            out.setdefault(o.case.id, o)
    return list(out.values())


def report(outcomes: list[Outcome], head: dict[str, Any], planned: int, stopped: str = "") -> str:
    lines = [
        "| Language | Places recognised | Said there too early | Failed |",
        "|---|---:|---:|---:|",
    ]
    places = [o for o in outcomes if o.case.want == "there"]
    others = [o for o in outcomes if o.case.want == "on"]
    for lang in (*LANGS, "both"):
        p, q = ([o for o in rows if lang in (o.case.lang, "both")] for rows in (places, others))
        lines.append(
            f"| {lang} | {sum(o.verdict == 'right' for o in p)}/{len(p)} "
            f"| {sum(o.verdict == 'wrong' for o in q)}/{len(q)} "
            f"| {sum(o.verdict == 'error' for o in p + q)} |"
        )
    found = sum(o.verdict == "right" for o in places)
    false = sum(o.verdict == "wrong" for o in others)
    whole = len(outcomes) == planned and not any(o.verdict == "error" for o in outcomes)
    if false > MAX_FALSE:
        verdict = "does not pass"
    elif not whole:
        verdict = "not finished"
    else:
        verdict = "passes" if places and found >= MIN_FOUND * len(places) else "does not pass"
    lines.append(f"\n{len(outcomes)} of {planned} asked: {verdict}.")
    slow = sum(
        any(p["error"] == "timeout" for r in o.decision.get("rounds", ()) for p in r["picks"])
        for o in outcomes
    )
    lines.append(f"\nNo reply in time: {slow}. Cost about ${sum(o.dollars for o in outcomes):.2f}.")
    if stopped:
        lines.append(f"\nStopped early: {stopped}.")
    for title, verdict in (
        ("Said there too early", "wrong"),
        ("Places missed", "missed"),
        ("Failed", "error"),
    ):
        bad = [o for o in outcomes if o.verdict == verdict]
        if bad:
            lines += [f"\n{title}:\n", *(f"- {o.case.id}: {o.case.goal}" for o in bad)]
    lines.append(f"\nRun {head['label']}: {head['started']}, commit {head['commit']}")
    return "\n".join(lines)
