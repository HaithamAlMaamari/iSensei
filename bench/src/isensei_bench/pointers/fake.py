"""Pointers with known scores, used to test the bench itself. They call no model."""

from __future__ import annotations

from typing import Any

from isensei_bench.load import TestSet
from isensei_bench.match import resolve
from isensei_bench.model import Case, Decision


class OraclePointer:
    """Always right: points at the first candidate that is an accepted target."""

    name = "oracle"

    def __init__(self, ts: TestSet) -> None:
        self._ts = ts

    def describe(self) -> dict[str, Any]:
        return {"pointer": self.name}

    async def decide(self, case: Case) -> Decision:
        for tid in case.item.targets:
            ids = resolve(self._ts.target(case.item.app, tid), case.screen)
            if ids:
                return Decision(
                    "point",
                    candidate_id=ids[0],
                    risk=case.item.risk,
                    trace=[{"round": 1, "role": "oracle", "model": "-", "pick": ids[0]}],
                )
        return Decision("none", trace=[{"round": 1, "role": "oracle", "model": "-", "pick": None}])


class RefusePointer:
    name = "refuse"

    def describe(self) -> dict[str, Any]:
        return {"pointer": self.name}

    async def decide(self, case: Case) -> Decision:
        return Decision("not_sure")


class FirstMarkPointer:
    name = "first"

    def describe(self) -> dict[str, Any]:
        return {"pointer": self.name}

    async def decide(self, case: Case) -> Decision:
        return Decision("point", candidate_id=1)
