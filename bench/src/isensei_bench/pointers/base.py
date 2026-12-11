"""The pointer interface and the registry of pointers the CLI can run."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path
from typing import Any, Protocol

from isensei_bench.load import TestSet
from isensei_bench.model import Case, Decision


class Pointer(Protocol):
    name: str

    def describe(self) -> dict[str, Any]:
        """What is being scored (models per role, settings). Goes into the report."""
        ...

    async def decide(self, case: Case) -> Decision: ...


Factory = Callable[[TestSet, Path | None, list[str]], Pointer]


def _oracle(ts: TestSet, config: Path | None, roles: list[str]) -> Pointer:
    from isensei_bench.pointers.fake import OraclePointer

    return OraclePointer(ts)


def _refuse(ts: TestSet, config: Path | None, roles: list[str]) -> Pointer:
    from isensei_bench.pointers.fake import RefusePointer

    return RefusePointer()


def _first(ts: TestSet, config: Path | None, roles: list[str]) -> Pointer:
    from isensei_bench.pointers.fake import FirstMarkPointer

    return FirstMarkPointer()


def _baseline(ts: TestSet, config: Path | None, roles: list[str]) -> Pointer:
    from isensei_bench.pointers.baseline import BaselinePointer

    return BaselinePointer.from_config(config, roles or ["picker"])


def _wp4(ts: TestSet, config: Path | None, roles: list[str]) -> Pointer:
    from isensei_bench.pointers.wp4 import Wp4Pointer

    return Wp4Pointer.from_config(config, roles)


POINTERS: dict[str, tuple[Factory, str]] = {
    "wp4": (_wp4, "the product's pointing logic (WP4): picker + checker, zoom re-check, abstain"),
    "baseline": (_baseline, "one or more models pick a mark; point only if all agree"),
    "oracle": (_oracle, "test only: always right (checks the bench itself)"),
    "refuse": (_refuse, "test only: never points"),
    "first": (_first, "test only: always points at mark 1"),
}


def make_pointer(
    name: str, ts: TestSet, config: Path | None = None, roles: list[str] | None = None
) -> Pointer:
    if name not in POINTERS:
        raise ValueError(f"unknown pointer '{name}'; choose from {sorted(POINTERS)}")
    return POINTERS[name][0](ts, config, roles or [])
