"""A stand-in brain that plays back recorded model replies, role by role, in order.

For offline tests and evals: no network, no keys.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from typing import Any

from isensei_sidecar.brain.adapter import RoleOutcome
from isensei_sidecar.brain.types import AdapterError, ChatRequest, ChatResult, Usage


@dataclass
class _Roles:
    roles: dict[str, Any]


@dataclass
class ReplayBrain:
    """``replies`` maps role -> replies in call order. A reply is the model's text, or
    an adapter error code prefixed with ``!`` (e.g. ``"!timeout"``)."""

    replies: Mapping[str, Sequence[str]]
    model_names: Mapping[str, str] = field(default_factory=dict)
    requests: list[tuple[tuple[str, ...], ChatRequest]] = field(default_factory=list)
    _next: dict[str, int] = field(default_factory=dict)

    @property
    def config(self) -> _Roles:
        return _Roles({r: None for r in self.replies})

    async def ask_roles(self, roles: Sequence[str], request: ChatRequest) -> list[RoleOutcome]:
        self.requests.append((tuple(roles), request))
        out: list[RoleOutcome] = []
        for role in roles:
            i = self._next.get(role, 0)
            self._next[role] = i + 1
            queue = self.replies.get(role, ())
            if i >= len(queue):
                err = AdapterError("bad_response", f"no recorded reply {i + 1} for '{role}'")
                out.append(RoleOutcome(role, error=err))
            elif queue[i].startswith("!"):
                out.append(RoleOutcome(role, error=AdapterError(queue[i][1:], "recorded error")))  # type: ignore[arg-type]
            else:
                result = ChatResult(
                    text=queue[i],
                    provider="replay",
                    model=self.model_names.get(role, f"replay-{role}"),
                    usage=Usage(input_tokens=1000, output_tokens=50),
                    latency_ms=100,
                )
                out.append(RoleOutcome(role, result=result))
        return out

    def calls(self, role: str) -> int:
        return self._next.get(role, 0)
