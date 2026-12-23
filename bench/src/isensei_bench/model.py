"""Plain types for the pointing test set.

An item is a typed question asked on one screen state of a public app, with the
controls that would be a right answer, named by type and name per UI language
(never by coordinates), or "none" when nothing on that screen answers it.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Literal

Lang = Literal["en", "ar"]
LANGS: tuple[Lang, ...] = ("en", "ar")

# How the question is put. Reported separately so weak spots show.
Kind = Literal[
    "direct",  # names the control: "Where is the Bold button?"
    "task",  # describes the goal: "How do I make this bold?"
    "first_step",  # the target is the first click of a longer path (a menu, a tab)
    "none",  # nothing on this screen answers it; the pointer must not point
]
KINDS: tuple[Kind, ...] = ("direct", "task", "first_step", "none")

Risk = Literal["delete", "send", "pay"]
RISKS: tuple[Risk, ...] = ("delete", "send", "pay")

# What a pointer may answer. Everything but "point" and "error" is a refusal.
Action = Literal["point", "none", "not_sure", "cannot_see", "error"]
REFUSALS: frozenset[str] = frozenset({"none", "not_sure", "cannot_see"})


@dataclass(frozen=True)
class Target:
    """One control in an app, described the way a person would recognise it."""

    app: str
    id: str
    types: tuple[str, ...]  # any of these control types; empty means any type
    names: dict[str, tuple[str, ...]]  # UI language -> accepted names ("Sort*" = prefix)
    containers: dict[str, tuple[str, ...]] = field(default_factory=dict)  # optional filter
    automation_id: str = ""  # language-neutral id; matched first, names are the fallback
    # UI language -> names of the panel header it must sit under (see match.in_section)
    section: dict[str, tuple[str, ...]] = field(default_factory=dict)
    where: str = ""  # human hint: "Formatting toolbar"
    note: str = ""


@dataclass(frozen=True)
class State:
    """A screen state of an app, and how to reach it by hand."""

    app: str
    id: str
    title: str
    setup: tuple[str, ...]
    processes: tuple[str, ...]  # executable names the captured window may belong to
    opened_by: tuple[str, ...] = ()  # targets that open this screen when pressed


@dataclass(frozen=True)
class Item:
    id: str
    app: str
    state: str
    lang: Lang  # the question's language; scores are reported per this
    question: str
    targets: tuple[str, ...]  # target ids; empty means "none on this screen"
    kind: Kind
    ui: tuple[Lang, ...]  # UI languages to ask it on
    risk: Risk | None = None
    note: str = ""
    source: str = ""  # file it came from

    @property
    def expects_none(self) -> bool:
        return not self.targets


@dataclass(frozen=True)
class Screen:
    """A captured screen: WP2's debug dump plus the window image (public apps only)."""

    app: str
    state: str
    ui: Lang
    path: Path
    meta: dict[str, Any]
    dump: dict[str, Any]
    image_png: bytes | None
    synthetic: bool = False

    @property
    def key(self) -> str:
        return f"{self.app}/{self.state}.{self.ui}"

    @property
    def candidates(self) -> list[dict[str, Any]]:
        cands = self.dump.get("candidates") or []
        return list(cands)

    def candidate(self, cid: int) -> dict[str, Any] | None:
        for c in self.candidates:
            if c.get("id") == cid:
                return c
        return None


@dataclass(frozen=True)
class Case:
    """One item asked on one captured screen."""

    item: Item
    screen: Screen

    @property
    def id(self) -> str:
        return f"{self.item.id}@{self.screen.ui}"


@dataclass
class Decision:
    """What a pointer answered for one case."""

    action: Action
    candidate_id: int | None = None
    point: tuple[float, float] | None = None  # physical screen px, raw-vision fallback only
    rect: dict[str, int] | None = None  # box pointed at, a part of the control if only that
    risk: str | None = None
    explanation: str = ""
    latency_ms: int = 0
    input_tokens: int = 0  # all input, cached or not
    output_tokens: int = 0
    cache_read_tokens: int = 0  # input read from the prompt cache (billed at a fraction)
    cache_write_tokens: int = 0  # input written to the prompt cache (billed a little extra)
    # Each model's own pick per round: {"round": 1, "role": "picker", "model": ..., "pick": 7}
    # where pick is a mark number or None for "none" / no answer.
    trace: list[dict[str, Any]] = field(default_factory=list)
    error: str = ""

    def to_json(self) -> dict[str, Any]:
        return {
            "action": self.action,
            "candidate_id": self.candidate_id,
            "point": list(self.point) if self.point else None,
            "rect": self.rect,
            "risk": self.risk,
            "explanation": self.explanation[:600],
            "latency_ms": self.latency_ms,
            "input_tokens": self.input_tokens,
            "output_tokens": self.output_tokens,
            "cache_read_tokens": self.cache_read_tokens,
            "cache_write_tokens": self.cache_write_tokens,
            "trace": self.trace,
            "error": self.error[:400],
        }

    @staticmethod
    def from_json(obj: dict[str, Any]) -> Decision:
        point = obj.get("point")
        return Decision(
            action=obj["action"],
            candidate_id=obj.get("candidate_id"),
            point=(float(point[0]), float(point[1])) if point else None,
            rect=obj.get("rect"),
            risk=obj.get("risk"),
            explanation=obj.get("explanation") or "",
            latency_ms=int(obj.get("latency_ms") or 0),
            input_tokens=int(obj.get("input_tokens") or 0),
            output_tokens=int(obj.get("output_tokens") or 0),
            cache_read_tokens=int(obj.get("cache_read_tokens") or 0),
            cache_write_tokens=int(obj.get("cache_write_tokens") or 0),
            trace=list(obj.get("trace") or []),
            error=obj.get("error") or "",
        )
