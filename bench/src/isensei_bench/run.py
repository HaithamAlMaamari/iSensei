"""Ask a pointer every case and record its decisions in a JSON Lines file.

The file holds the decisions, not the scores: the report scores them against the
current target catalogue, so fixing a target name never needs a paid re-run.
"""

from __future__ import annotations

import asyncio
import datetime as dt
import json
import subprocess
from collections.abc import Callable, Iterable
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from isensei_bench.load import TestSet
from isensei_bench.match import candidate_at, resolve, screen_digest
from isensei_bench.model import Case, Decision, Item
from isensei_bench.pointers.base import Pointer

RESULTS_DIR = Path(__file__).resolve().parents[2] / "results"
SCHEMA = "isensei.bench.pointing.results/1"

_CANDIDATE_KEYS = ("id", "control_type", "name", "ocr_text", "automation_id", "containers", "rect")


@dataclass(frozen=True)
class Selection:
    apps: tuple[str, ...] = ()
    langs: tuple[str, ...] = ()
    uis: tuple[str, ...] = ()
    states: tuple[str, ...] = ()
    ids: tuple[str, ...] = ()
    limit: int = 0

    def keeps(self, item: Item, ui: str) -> bool:
        return (
            (not self.apps or item.app in self.apps)
            and (not self.langs or item.lang in self.langs)
            and (not self.uis or ui in self.uis)
            and (not self.states or item.state in self.states)
            and (not self.ids or item.id in self.ids)
        )


def build_cases(
    ts: TestSet, sel: Selection = Selection()
) -> tuple[list[Case], list[tuple[Item, str]]]:
    """Cases that can run now, and (item, ui) pairs still waiting for a captured screen."""
    cases: list[Case] = []
    pending: list[tuple[Item, str]] = []
    for item in ts.items:
        for ui in item.ui:
            if not sel.keeps(item, ui):
                continue
            screen = ts.screen_for(item, ui)
            if screen is None:
                pending.append((item, ui))
            else:
                cases.append(Case(item, screen))
    if sel.limit:
        cases = cases[: sel.limit]
    return cases, pending


def candidate_snapshot(c: dict[str, Any] | None) -> dict[str, Any] | None:
    if c is None:
        return None
    return {k: c[k] for k in _CANDIDATE_KEYS if k in c}


def is_broken(ts: TestSet, case: Case) -> bool:
    """An item whose accepted targets are all missing from its screen cannot be scored."""
    if case.item.expects_none:
        return False
    return not any(resolve(ts.target(case.item.app, t), case.screen) for t in case.item.targets)


def record(ts: TestSet, case: Case, d: Decision | None) -> dict[str, Any]:
    picked: dict[str, Any] | None = None
    if d is not None and d.action == "point":
        if d.candidate_id is not None:
            picked = candidate_snapshot(case.screen.candidate(d.candidate_id))
        elif d.point is not None:
            picked = candidate_snapshot(candidate_at(case.screen, *d.point))
    if d is not None:
        for step in d.trace:
            pick = step.get("pick")
            if isinstance(pick, int):
                step["pick_candidate"] = candidate_snapshot(case.screen.candidate(pick))
    it = case.item
    return {
        "type": "case",
        "case": case.id,
        "item": it.id,
        "app": it.app,
        "state": it.state,
        "lang": it.lang,
        "ui": case.screen.ui,
        "kind": it.kind,
        "question": it.question,
        "targets": list(it.targets),
        "risk": it.risk,
        "screen": case.screen.key,
        "screen_digest": screen_digest(case.screen),
        "synthetic": case.screen.synthetic,
        "broken": d is None,
        "decision": (d or Decision("error", error="not run: no target on screen")).to_json(),
        "picked": picked,
    }


def git_commit() -> str:
    try:
        out = subprocess.run(  # noqa: S603
            ["git", "rev-parse", "--short", "HEAD"],  # noqa: S607
            capture_output=True,
            text=True,
            timeout=5,
            check=False,
        )
        return out.stdout.strip()
    except OSError:
        return ""


async def run_cases(
    ts: TestSet,
    pointer: Pointer,
    cases: Iterable[Case],
    concurrency: int = 4,
    progress: Callable[[int, int, dict[str, Any]], None] | None = None,
    stop: Callable[[], bool] | None = None,
    sink: Callable[[dict[str, Any]], None] | None = None,
) -> list[dict[str, Any]]:
    """Runs the cases one screen at a time. On each screen the first case runs alone
    and the rest follow, so they read the screenshot and box list from the prompt
    cache that the first one wrote (a cache entry is readable only once the reply
    that wrote it has started). Records come back in the order given.

    Once ``stop`` says so no further case is asked, and cases not asked have no record.
    ``sink`` gets each record as soon as it is there, so a paid answer is never lost."""
    cases = list(cases)
    sem = asyncio.Semaphore(max(1, concurrency))
    done = 0
    out: list[dict[str, Any] | None] = [None] * len(cases)

    async def one(i: int, case: Case) -> None:
        nonlocal done
        if is_broken(ts, case):
            rec = record(ts, case, None)
        else:
            async with sem:
                if stop is not None and stop():
                    return
                try:
                    d = await pointer.decide(case)
                except Exception as exc:  # keep going; the report lists errors
                    d = Decision("error", error=f"{type(exc).__name__}")
            rec = record(ts, case, d)
        out[i] = rec
        done += 1
        if sink:
            sink(rec)
        if progress:
            progress(done, len(cases), rec)

    by_screen: dict[str, list[int]] = {}
    for i, c in enumerate(cases):
        by_screen.setdefault(c.screen.key, []).append(i)
    for indexes in by_screen.values():
        first, rest = indexes[0], indexes[1:]
        await one(first, cases[first])
        await asyncio.gather(*(one(i, cases[i]) for i in rest))
    return [r for r in out if r is not None]


def header(pointer: Pointer, label: str, sel: Selection) -> dict[str, Any]:
    return {
        "type": "run",
        "schema": SCHEMA,
        "label": label,
        "started": dt.datetime.now(dt.UTC).isoformat(timespec="seconds"),
        "commit": git_commit(),
        "setup": pointer.describe(),
        "selection": {k: v for k, v in sel.__dict__.items() if v},
    }


def write_results(path: Path, head: dict[str, Any], records: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(head, ensure_ascii=False) + "\n")
        for rec in records:
            f.write(json.dumps(rec, ensure_ascii=False) + "\n")


def read_results(path: Path) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    head: dict[str, Any] = {}
    records: list[dict[str, Any]] = []
    with path.open(encoding="utf-8") as f:
        for line in f:
            if not line.strip():
                continue
            obj = json.loads(line)
            if obj.get("type") == "run":
                head = obj
            elif obj.get("type") == "case":
                records.append(obj)
    return head, records
