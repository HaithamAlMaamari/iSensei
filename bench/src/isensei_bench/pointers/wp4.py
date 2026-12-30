"""Adapter for the product's pointing logic (WP4, ``isensei_sidecar.point``).

Interface:
``await decide(brain, PointRequest.from_json({question, language, snapshot, settings}))``;
``Decision.to_json()`` gives action (point | none | not_sure | cannot_see | error),
target (mark id, 0 for an unmarked control), risk, latency, usage and rounds of picks.
"""

from __future__ import annotations

import base64
import time
from pathlib import Path
from typing import Any

from isensei_sidecar.brain import Brain, load_config
from isensei_sidecar.keys import KeyringStore
from isensei_sidecar.point import PointRequest, decide
from isensei_sidecar.redact import redact

from isensei_bench.docs import Meter
from isensei_bench.model import Case, Decision
from isensei_bench.pointers.saved import SavedReplies, SavedRuns


def snapshot_json(case: Case) -> dict[str, Any]:
    dump = case.screen.dump
    window = dump.get("window") or {}
    snap: dict[str, Any] = {
        "status": dump.get("status", "ok"),
        "window": {"rect": window.get("rect"), "rtl_layout": bool(window.get("rtl_layout"))},
        "candidates": case.screen.candidates,
    }
    if case.screen.image_png:
        snap["image"] = {"png": base64.b64encode(case.screen.image_png).decode("ascii")}
    return snap


def request_json(case: Case) -> dict[str, Any]:
    return {
        "question": case.item.question,
        "language": case.item.lang,
        "snapshot": snapshot_json(case),
    }


def _get(obj: Any, name: str, default: Any = None) -> Any:
    if isinstance(obj, dict):
        return obj.get(name, default)
    return getattr(obj, name, default)


def to_decision(result: Any) -> Decision:
    """Map WP4's ``Decision.to_json()`` onto the bench's Decision."""
    if hasattr(result, "to_json") and not isinstance(result, dict):
        result = result.to_json()
    action = str(_get(result, "action", "error"))
    if action not in ("point", "none", "not_sure", "cannot_see", "error"):
        action = "error"
    target = _get(result, "target") or None
    cid: int | None = None
    point: tuple[float, float] | None = None
    if target is not None:
        tid = _get(target, "id")
        if isinstance(tid, int) and tid > 0:
            cid = tid
        else:  # raw-vision hit on a control without a mark: score where it points
            r = _get(target, "rect") or {}
            if all(k in r for k in ("left", "top", "right", "bottom")):
                point = ((r["left"] + r["right"]) / 2, (r["top"] + r["bottom"]) / 2)
    risk = _get(result, "risk")
    if isinstance(risk, dict):
        kinds = risk.get("kinds") or []
        risk = kinds[0] if kinds else None
    usage = _get(result, "usage") or {}
    trace = []
    for n, rnd in enumerate(_get(result, "rounds") or [], 1):
        for pick in _get(rnd, "picks") or []:
            box = _get(pick, "box")
            trace.append(
                {
                    "round": n,
                    "kind": str(_get(rnd, "kind", "")),
                    "role": str(_get(pick, "role", "?")),
                    "model": str(_get(pick, "model", "?")),
                    "pick": box if isinstance(box, int) and box > 0 else None,
                    "confidence": _get(pick, "confidence"),
                    "also_ok": list(_get(pick, "also_ok") or []),
                    "error": _get(pick, "error"),
                    "ms": _get(pick, "latency_ms"),
                    # Per call, so cost and cache hits can be split by model.
                    "usage": dict(_get(pick, "usage") or {}),
                }
            )
    return Decision(
        action=action,  # type: ignore[arg-type]
        candidate_id=cid,
        point=point,
        rect=dict(_get(target, "rect") or {}) or None,
        risk=risk if isinstance(risk, str) else None,
        explanation=str(_get(result, "explanation", "") or ""),
        latency_ms=int(_get(result, "latency_ms", 0) or 0),
        input_tokens=int(_get(usage, "input_tokens", 0) or 0),
        output_tokens=int(_get(usage, "output_tokens", 0) or 0),
        cache_read_tokens=int(_get(usage, "cache_read_tokens", 0) or 0),
        cache_write_tokens=int(_get(usage, "cache_write_tokens", 0) or 0),
        trace=trace,
        error=redact(str(_get(result, "reason", "") or "")) if action == "error" else "",
    )


class Wp4Pointer:
    name = "wp4"

    def __init__(
        self, brain: Any, roles: list[str] | None = None, saved: SavedRuns | None = None
    ) -> None:
        # A Brain, or anything with .config.roles and ask_roles (tests); its cost is kept.
        self._brain = Meter(brain)
        # Play back what these runs hold and ask only the quick checker live.
        self.saved = saved
        # Optional role names: picker, checker, grounder ("-" for none).
        self._settings: dict[str, Any] = {}
        # Ask each question as the first one of a step-by-step guide.
        self.guiding = False
        for key, value in zip(("picker", "checker", "grounder"), roles or [], strict=False):
            self._settings[key] = None if value in ("-", "none") else value

    @classmethod
    def from_config(cls, config: Path | None, roles: list[str] | None = None) -> Wp4Pointer:
        return cls(Brain(load_config(config), KeyringStore()), roles)

    @property
    def spent(self) -> float:
        """Dollars used so far."""
        return self._brain.spent

    def describe(self) -> dict[str, Any]:
        roles = {}
        for name, r in self._brain.config.roles.items():
            model = f"{getattr(r, 'provider', '?')}:{getattr(r, 'model', '?')}"
            effort = getattr(r, "effort", None)
            roles[name] = model + (f" effort={effort}" if effort else "")
        used = {k: v for k, v in self._settings.items()}
        if used:
            roles = {k: roles.get(v, "?") if v else "off" for k, v in used.items()}
        source = getattr(self._brain.config, "source", "")
        out = {"pointer": self.name, "roles": roles, "config": source}
        if self.guiding:
            out["guiding"] = True
        return out | {"saved_from": self.saved.names} if self.saved else out

    def _request(self, case: Case) -> PointRequest:
        obj = request_json(case)
        if self._settings:
            obj["settings"] = dict(self._settings)
        if self.guiding:
            obj["guiding"] = True
        return PointRequest.from_json(obj)

    async def decide(self, case: Case) -> Decision:
        started = time.monotonic()
        try:
            before = self.saved.decision(case) if self.saved else None
            brain = SavedReplies(self._brain, before) if before else self._brain
            result = await decide(brain, self._request(case))
            d = to_decision(result)
        except Exception as exc:  # one failing case must not stop the run
            d = Decision("error", error=redact(f"{type(exc).__name__}: {exc}"))
        d.latency_ms = d.latency_ms or int((time.monotonic() - started) * 1000)
        return d
