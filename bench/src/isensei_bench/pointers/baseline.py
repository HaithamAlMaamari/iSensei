"""Baseline pointer: one or more models each pick a numbered mark, point only if all agree.

This is a plain reference to compare WP4 against, and a way to rank single models
before WP4 lands. It sends the window image plus a text list of the marks (type,
name, nearby text, box in image pixels). It draws nothing on the image.
"""

from __future__ import annotations

import base64
import json
import re
import time
from pathlib import Path
from typing import Any

from isensei_sidecar.brain import Brain, ChatRequest, ImagePart, Message, TextPart, load_config
from isensei_sidecar.keys import KeyringStore

from isensei_bench.model import Case, Decision

SYSTEM = """You help a person use a desktop app. You see one app window and a numbered list of
the controls on it ("marks"). The person asks how to do something. Pick the ONE mark they
should click next, or answer "none" if no mark on this screen is a right next step.
Never guess: if you are not sure, answer none. Reply with JSON only:
{"mark": <number or null>, "risk": "delete" | "send" | "pay" | null, "answer": "<one short
sentence in the question's language>"}"""

SCHEMA: dict[str, Any] = {
    "type": "object",
    "properties": {
        "mark": {"type": ["integer", "null"]},
        "risk": {"type": ["string", "null"], "enum": ["delete", "send", "pay", None]},
        "answer": {"type": "string"},
    },
    "required": ["mark", "risk", "answer"],
    "additionalProperties": False,
}

_JSON = re.compile(r"\{.*\}", re.DOTALL)


def marks_text(case: Case) -> str:
    window = (case.screen.dump.get("window") or {}).get("rect") or {}
    ox, oy = int(window.get("left", 0)), int(window.get("top", 0))
    lines = []
    for c in case.screen.candidates:
        r = c.get("rect") or {}
        x, y = int(r.get("left", 0)) - ox, int(r.get("top", 0)) - oy
        w = int(r.get("right", 0)) - int(r.get("left", 0))
        h = int(r.get("bottom", 0)) - int(r.get("top", 0))
        parts = [f"#{c['id']}", f"[{c.get('control_type', '?')}]", json.dumps(c.get("name", ""))]
        if c.get("nearby_text"):
            parts.append("near: " + "; ".join(c["nearby_text"]))
        if c.get("containers"):
            parts.append("in: " + " > ".join(c["containers"]))
        if c.get("value"):
            parts.append(f"value: {c['value']}")
        if c.get("enabled") is False:
            parts.append("disabled")
        parts.append(f"box x={x} y={y} w={w} h={h}")
        lines.append(" ".join(parts))
    return "\n".join(lines)


def build_request(case: Case) -> ChatRequest:
    lang = "Arabic" if case.item.lang == "ar" else "English"
    text = (
        f"Question ({lang}): {case.item.question}\n\n"
        f"Marks on this window (boxes in image pixels):\n{marks_text(case)}"
    )
    parts: list[TextPart | ImagePart] = []
    if case.screen.image_png:
        parts.append(ImagePart(base64.b64encode(case.screen.image_png).decode("ascii")))
    parts.append(TextPart(text))
    return ChatRequest(messages=(Message("user", tuple(parts)),), system=SYSTEM, json_schema=SCHEMA)


def parse_pick(text: str) -> tuple[int | None, str | None, str]:
    m = _JSON.search(text or "")
    if not m:
        raise ValueError("no JSON in reply")
    obj = json.loads(m.group(0))
    mark = obj.get("mark")
    if isinstance(mark, str) and mark.strip().lstrip("#").isdigit():
        mark = int(mark.strip().lstrip("#"))
    if mark is not None and not isinstance(mark, int):
        mark = None
    risk = obj.get("risk") if obj.get("risk") in ("delete", "send", "pay") else None
    return mark, risk, str(obj.get("answer") or "")


class BaselinePointer:
    name = "baseline"

    def __init__(self, brain: Brain, roles: list[str]) -> None:
        self._brain = brain
        self._roles = roles

    @classmethod
    def from_config(cls, config: Path | None, roles: list[str]) -> BaselinePointer:
        return cls(Brain(load_config(config), KeyringStore()), roles)

    def describe(self) -> dict[str, Any]:
        models = {}
        for r in self._roles:
            role, provider = self._brain.config.role(r)
            models[r] = f"{provider.id}:{role.model}" + (
                f" effort={role.effort}" if role.effort else ""
            )
        return {"pointer": self.name, "roles": models, "config": self._brain.config.source}

    async def decide(self, case: Case) -> Decision:
        started = time.monotonic()
        outcomes = await self._brain.ask_roles(self._roles, build_request(case))
        d = Decision("error")
        picks: list[int | None] = []
        risks: list[str | None] = []
        errors: list[str] = []
        for o in outcomes:
            model = self._brain.config.roles[o.role].model
            if o.result is None:
                err = o.error.code if o.error else "unknown"
                errors.append(f"{o.role}: {err}")
                d.trace.append(
                    {"round": 1, "role": o.role, "model": model, "pick": None, "error": err}
                )
                continue
            d.input_tokens += o.result.usage.input_tokens or 0
            d.output_tokens += o.result.usage.output_tokens or 0
            try:
                mark, risk, answer = parse_pick(o.result.text)
            except (ValueError, json.JSONDecodeError):
                errors.append(f"{o.role}: unreadable reply")
                d.trace.append(
                    {"round": 1, "role": o.role, "model": model, "pick": None, "error": "bad_json"}
                )
                continue
            picks.append(mark)
            risks.append(risk)
            if not d.explanation:
                d.explanation = answer
            d.trace.append({"round": 1, "role": o.role, "model": model, "pick": mark})
        d.latency_ms = int((time.monotonic() - started) * 1000)
        if errors:
            d.action, d.error = "error", "; ".join(errors)
        elif any(p is None for p in picks):
            d.action = "none" if all(p is None for p in picks) else "not_sure"
        elif len(set(picks)) == 1:
            d.action, d.candidate_id = "point", picks[0]
            d.risk = next((r for r in risks if r), None)
        else:
            d.action = "not_sure"
        return d
