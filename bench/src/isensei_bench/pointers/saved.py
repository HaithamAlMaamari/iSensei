"""Ask only the quick checker live, and play back everything else from saved runs.

The product asks a checker that can think less for a quick answer first, and in full only
when that disagrees with the picker. The picker's request and the full checker's request
have not changed by that, so their saved replies still stand: the test pays for the quick
answers alone. A saved case counts only for the same screen (``screen_digest``) and the
same question; without one, everything is asked live. Runs from before 2026-12-16 evening
put the question before the list of boxes: the same content in another order.

Saved traces keep picks, not words, so "a control without a mark is visible" and risks are
not played back.
"""

from __future__ import annotations

import json
from collections import defaultdict
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from isensei_sidecar.brain.adapter import RoleOutcome
from isensei_sidecar.brain.types import AdapterError, ChatRequest, ChatResult

from isensei_bench.match import screen_digest
from isensei_bench.model import Case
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


def _outcome(role: str, saved: str) -> RoleOutcome:
    if saved.startswith("!"):
        return RoleOutcome(role, error=AdapterError("bad_response", "recorded error"))
    return RoleOutcome(role, result=ChatResult(text=saved, provider="saved", model="saved"))


class SavedReplies:
    """One question: the picker's first reply is saved and the quick checker is live. When
    they disagree, the checker's full reply and the later rounds are saved too."""

    def __init__(self, brain: Any, decision: dict[str, Any]) -> None:
        self.brain = brain
        self.replies, order = replies_from_trace(decision.get("trace") or [])
        self.usable = len(order) == 2 and all(not self.replies[r][0].startswith("!") for r in order)
        self.first = True
        self.quick: tuple[str, ...] = ("",)  # the role whose quick answer was asked live
        self.in_full = False  # that role was then asked in full, as in the saved run

    @property
    def config(self) -> Any:
        return self.brain.config

    async def ask_roles(self, roles: Sequence[str], request: ChatRequest) -> list[RoleOutcome]:
        first, self.first = self.first, False
        if first and self.usable and request.light:
            self.quick = tuple(request.light)
            got = {o.role: o for o in await self.brain.ask_roles(self.quick, request)}
            return [got.get(r) or _outcome(r, self.replies[r].pop(0)) for r in roles]
        self.in_full = self.in_full or (tuple(roles) == self.quick)
        if self.in_full and all(self.replies.get(r) for r in roles):
            return [_outcome(r, self.replies[r].pop(0)) for r in roles]
        self.in_full, self.quick = False, ("",)
        return list(await self.brain.ask_roles(roles, request))


class SavedRuns:
    """The last saved answer of each case that fits its screen and its question of today,
    over several result files."""

    def __init__(self, paths: Sequence[Path]) -> None:
        self.names = [p.name for p in paths]
        self.records: dict[str, list[dict[str, Any]]] = defaultdict(list)
        for path in paths:
            _, records = read_results(path)
            for rec in records:
                if not rec.get("broken"):
                    self.records[rec["case"]].append(rec)

    def decision(self, case: Case) -> dict[str, Any] | None:
        now = (screen_digest(case.screen), case.item.question)
        for rec in reversed(self.records.get(case.id, [])):
            if (rec.get("screen_digest"), rec.get("question")) == now:
                return dict(rec["decision"])
        return None

    def disagreed(self, case: Case) -> bool:
        """The two models' first full answers differed: only there can a quick checker
        change what comes out."""
        decision = self.decision(case)
        picks = [s.get("pick") for s in (decision or {}).get("trace") or [] if s["round"] == 1]
        return len(set(picks)) > 1
