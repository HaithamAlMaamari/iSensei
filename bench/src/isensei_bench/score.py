"""Turn recorded decisions into right / wrong / refused, and roll them up.

Rules (SPEC v0.4, pass bar):

- right: pointed at a control the item accepts, or did not point when the item's
  answer is "not on this screen".
- wrong: pointed at any other control, at nothing, or at anything when the answer
  is "not on this screen".
- refused: said none / not sure / can't see when a right control was on screen.
  A refusal is never wrong.
- error: the pointer failed (network, key, crash). Counted in the total, never right.

Pass bar per question language, on the demo app's items: right >= 90% and wrong < 2%.
"""

from __future__ import annotations

import math
from collections import defaultdict
from collections.abc import Callable, Iterable
from dataclasses import dataclass, field
from typing import Any

from isensei_bench.load import TestSet
from isensei_bench.match import screen_digest, target_matches
from isensei_bench.model import REFUSALS, Screen

PASS_RIGHT = 0.90
PASS_WRONG = 0.02

Outcome = str  # "right" | "wrong" | "refused" | "error" | "broken"
OUTCOMES = ("right", "wrong", "refused", "error")


def _screen_of(ts: TestSet, rec: dict[str, Any]) -> Screen | None:
    """The screen a result was recorded on, if it is still the same capture."""
    app, _, rest = str(rec.get("screen", "")).partition("/")
    state, _, ui = rest.rpartition(".")
    screen = ts.screens.get((app, state, ui))
    if screen is None or screen_digest(screen) != rec.get("screen_digest"):
        return None
    return screen


def targets_of(ts: TestSet, rec: dict[str, Any]) -> tuple[str, ...] | None:
    """The item's accepted targets as the key has them now, so a corrected key
    re-scores old results; the ones stored with the result if the item is gone.
    None if the question was reworded since: that result answered a different
    question and is left out, like a broken item."""
    it = ts.item(str(rec.get("item", "")))
    if it is None:
        return tuple(rec["targets"])
    if it.question != rec.get("question", it.question):
        return None
    return it.targets


def picked_is_target(
    ts: TestSet,
    app: str,
    ui: str,
    targets: Iterable[str],
    picked: dict[str, Any] | None,
    screen: Screen | None = None,
) -> bool:
    if picked is None:
        return False
    for tid in targets:
        t = ts.targets.get((app, tid))
        if t is not None and target_matches(t, picked, ui, screen):
            return True
    return False


def outcome_of(ts: TestSet, rec: dict[str, Any]) -> Outcome:
    if rec.get("broken"):
        return "broken"
    action = rec["decision"]["action"]
    if action == "error":
        return "error"
    targets = targets_of(ts, rec)
    if targets is None:
        return "broken"
    expects_none = not targets
    if action in REFUSALS:
        return "right" if expects_none else "refused"
    if expects_none:
        return "wrong"
    ok = picked_is_target(
        ts, rec["app"], rec["ui"], targets, rec.get("picked"), _screen_of(ts, rec)
    )
    return "right" if ok else "wrong"


def solo_outcome(ts: TestSet, rec: dict[str, Any], step: dict[str, Any]) -> Outcome:
    """What one model's own pick (from the trace) would have scored, had it decided alone."""
    targets = targets_of(ts, rec)
    if targets is None:
        return "broken"
    expects_none = not targets
    if step.get("pick") is None:
        return "right" if expects_none else "refused"
    if expects_none:
        return "wrong"
    ok = picked_is_target(
        ts, rec["app"], rec["ui"], targets, step.get("pick_candidate"), _screen_of(ts, rec)
    )
    return "right" if ok else "wrong"


def wilson(k: int, n: int, z: float = 1.96) -> tuple[float, float]:
    """95% Wilson score interval for k successes out of n."""
    if n == 0:
        return (0.0, 1.0)
    p = k / n
    d = 1 + z * z / n
    centre = (p + z * z / (2 * n)) / d
    half = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / d
    return (max(0.0, centre - half), min(1.0, centre + half))


@dataclass
class Tally:
    counts: dict[str, int] = field(default_factory=lambda: dict.fromkeys(OUTCOMES, 0))
    latencies: list[int] = field(default_factory=list)
    input_tokens: int = 0
    output_tokens: int = 0
    cache_read_tokens: int = 0
    cache_write_tokens: int = 0

    def add(self, outcome: Outcome, rec: dict[str, Any]) -> None:
        self.counts[outcome] = self.counts.get(outcome, 0) + 1
        d = rec["decision"]
        if d.get("latency_ms"):
            self.latencies.append(int(d["latency_ms"]))
        self.input_tokens += int(d.get("input_tokens") or 0)
        self.output_tokens += int(d.get("output_tokens") or 0)
        self.cache_read_tokens += int(d.get("cache_read_tokens") or 0)
        self.cache_write_tokens += int(d.get("cache_write_tokens") or 0)

    @property
    def n(self) -> int:
        return sum(self.counts.get(o, 0) for o in OUTCOMES)

    def rate(self, outcome: str) -> float:
        return self.counts.get(outcome, 0) / self.n if self.n else 0.0

    def interval(self, outcome: str) -> tuple[float, float]:
        return wilson(self.counts.get(outcome, 0), self.n)

    def passes(self) -> bool:
        return self.n > 0 and self.rate("right") >= PASS_RIGHT and self.rate("wrong") < PASS_WRONG

    def percentile(self, p: float) -> int:
        if not self.latencies:
            return 0
        xs = sorted(self.latencies)
        return xs[min(len(xs) - 1, int(round(p * (len(xs) - 1))))]


def tally_by(
    ts: TestSet, records: Iterable[dict[str, Any]], key: Callable[[dict[str, Any]], Any]
) -> dict[Any, Tally]:
    out: dict[Any, Tally] = defaultdict(Tally)
    for rec in records:
        o = outcome_of(ts, rec)
        if o == "broken":
            continue
        out[key(rec)].add(o, rec)
    return dict(out)


@dataclass
class CheckerStats:
    """How a second model changes the first model's picks (needs a trace with both roles)."""

    cases: int = 0
    first_wrong: int = 0
    caught: int = 0  # first model's wrong pick did not become a wrong point
    first_right: int = 0
    lost: int = 0  # first model was right but the final answer was not


def checker_stats(
    ts: TestSet, records: Iterable[dict[str, Any]], first: str = "picker"
) -> CheckerStats:
    st = CheckerStats()
    for rec in records:
        if outcome_of(ts, rec) in ("broken", "error"):
            continue
        steps = [s for s in rec["decision"].get("trace") or [] if s.get("round", 1) == 1]
        mine = [s for s in steps if s.get("role") == first]
        if not mine or len({s.get("role") for s in steps}) < 2:
            continue
        st.cases += 1
        solo = solo_outcome(ts, rec, mine[0])
        final = outcome_of(ts, rec)
        if solo == "wrong":
            st.first_wrong += 1
            if final != "wrong":
                st.caught += 1
        elif solo == "right":
            st.first_right += 1
            if final != "right":
                st.lost += 1
    return st


def solo_tallies(ts: TestSet, records: Iterable[dict[str, Any]]) -> dict[tuple[str, str], Tally]:
    """Per (role, question language): each model's score had it decided alone (round 1)."""
    out: dict[tuple[str, str], Tally] = defaultdict(Tally)
    for rec in records:
        if outcome_of(ts, rec) in ("broken", "error"):
            continue
        seen: set[str] = set()
        for step in rec["decision"].get("trace") or []:
            role = str(step.get("role") or "?")
            if step.get("round", 1) != 1 or role in seen:
                continue
            seen.add(role)
            label = f"{role} ({step.get('model', '?')})"
            out[(label, rec["lang"])].add(solo_outcome(ts, rec, step), {"decision": {}})
    return dict(out)
