"""Replay a recorded run through the current pointing logic, with no model calls.

Each case's trace holds every role's pick and confidence per round. Played back
in order through ``ReplayBrain``, they reproduce what the models said, so a change
to the agreement rules (``isensei_sidecar.point.decide``) can be scored for free.

Limits: the trace keeps picks, not the models' words, so explanations come back
empty and risk comes only from words in the question and target name. If the
new logic asks a question the recording never asked (an extra round, a different
view, such as a runoff where the recording had a zoom), the recorded answer does
not stand in for it; such cases are counted as ``unreplayable`` and show as errors,
so they are not mistaken for refusals the models made. Replay a recording made
with the same round kinds as the logic under test.
Grounder points are not in the trace, so grounder rounds cannot be replayed.
"""

from __future__ import annotations

import json
from collections import defaultdict
from pathlib import Path
from typing import Any

from isensei_sidecar.point.replay import ReplayBrain

from isensei_bench.model import Case, Decision
from isensei_bench.pointers.wp4 import Wp4Pointer
from isensei_bench.run import read_results


def _reply(step: dict[str, Any]) -> str:
    if step.get("error"):
        return "!" + str(step["error"])
    return json.dumps(
        {
            "box": step.get("pick"),
            "answer": "",
            "risk": [],
            "confidence": step.get("confidence") or "low",
            "unmarked_visible": False,
            "also_ok": step.get("also_ok") or [],
        }
    )


def replies_from_trace(trace: list[dict[str, Any]]) -> tuple[dict[str, list[str]], list[str]]:
    """Role -> recorded replies in call order, and the roles in first-round order
    (picker first, then checker)."""
    replies: dict[str, list[str]] = defaultdict(list)
    order: list[str] = []
    for step in sorted(trace, key=lambda s: int(s.get("round", 0))):
        role = str(step.get("role", "?"))
        if step.get("kind") == "ground":
            continue
        if step.get("round") == 1 and role not in order:
            order.append(role)
        replies[role].append(_reply(step))
    return dict(replies), order


def _kinds(trace: list[dict[str, Any]]) -> list[str]:
    """Round kinds in order (full, runoff, zoom...)."""
    kinds: dict[int, str] = {}
    for step in trace:
        kinds.setdefault(int(step.get("round", 0)), str(step.get("kind", "")))
    return [kinds[k] for k in sorted(kinds)]


def _same_prefix(new: list[str], recorded: list[str]) -> bool:
    """A recorded answer only stands in for one given to the same kind of view."""
    return new == recorded[: len(new)]


class ReplayPointer:
    name = "replay"

    def __init__(self, source: Path) -> None:
        self.source = source
        self.head, records = read_results(source)
        self.records = {r["case"]: r for r in records if not r.get("broken")}
        self.unreplayable: list[str] = []

    def case_ids(self) -> set[str]:
        return set(self.records)

    def describe(self) -> dict[str, Any]:
        setup = dict(self.head.get("setup") or {})
        return {
            "pointer": self.name,
            "replayed_from": self.head.get("label") or self.source.name,
            "recorded_commit": self.head.get("commit", ""),
            "roles": setup.get("roles", {}),
        }

    async def decide(self, case: Case) -> Decision:
        rec = self.records.get(case.id)
        if rec is None:
            return Decision("error", error="not in the recording")
        replies, order = replies_from_trace(rec["decision"].get("trace") or [])
        if not order:
            return Decision("error", error="no picks recorded")
        brain = ReplayBrain(replies)
        roles = [order[0], order[1] if len(order) > 1 else "-", "-"]
        d = await Wp4Pointer(brain, roles).decide(case)
        recorded_kinds = _kinds(rec["decision"].get("trace") or [])
        if any(brain.calls(r) > len(q) for r, q in replies.items()) or not _same_prefix(
            _kinds(d.trace), recorded_kinds
        ):
            self.unreplayable.append(case.id)
            d.action = "error"
            d.candidate_id = None
            d.point = None
            d.error = "unreplayable: the new logic asked a question the recording never asked"
        return d
