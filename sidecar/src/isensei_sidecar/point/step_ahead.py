"""The step after a typing step, asked while the person still types.

When a guide points at a field, the next question is known already: the same screen, the
same goal, and one more step, typing in that field. So it is asked at once, and its answer
is ready when the person stops typing. The rules for pointing are the same as always: both
models must agree, on the whole screen.

The answer counts only if nothing but the typed text has changed on the screen by then.
Otherwise, and for every answer other than a plain point, the question is asked again on
the new screen, as if nothing had been asked ahead.
"""

from __future__ import annotations

import asyncio
import logging
from dataclasses import replace

from isensei_sidecar.point.decide import Asker, decide
from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.types import (
    READABLE,
    Candidate,
    Decision,
    DoneStep,
    Guide,
    PointRequest,
    Snapshot,
)

log = logging.getLogger(__name__)

# How long to wait for an answer that isn't there yet. It has been on its way since the
# pointer reached the field, so this is less than asking again would take.
STEP_AHEAD_SECONDS = 4.0

# The fields where the app waits for typing, not for one press (`takes_text` in guide.rs).
TYPING_TYPES = frozenset({"Edit", "Spinner"})


class StepAhead:
    """Holds the answer for one step of one guide: the next question uses it or drops it."""

    def __init__(self) -> None:
        self._asked: PointRequest | None = None
        self._field: Candidate | None = None
        self._task: asyncio.Task[Decision] | None = None

    def start(self, brain: Asker, req: PointRequest, decision: Decision) -> None:
        """Called with each answer. Asks ahead only when a guide points at a field to type
        in, both models chose it, and the answer comes from no lesson or page."""
        self.drop()
        if not req.guiding or decision.action != "point" or decision.target is None:
            return
        if decision.lesson or decision.doc or decision.less_sure or decision.risk:
            return
        if req.settings.checker is None or req.settings.checker not in brain.config.roles:
            return
        field = next((c for c in req.snapshot.candidates if c.id == decision.target.id), None)
        if field is None or field.control_type not in TYPING_TYPES or field.masked:
            return
        guide = req.guide or Guide(steps=())
        self._field = field
        self._asked = replace(
            req,
            guide=replace(
                guide,
                steps=(*guide.steps, DoneStep(field.name, field.control_type, typed=True)),
                is_task=guide.is_task or decision.is_task,
                still_typing=True,
            ),
        )
        self._task = asyncio.create_task(decide(brain, self._asked))

    async def take(self, req: PointRequest, wait: float = STEP_AHEAD_SECONDS) -> Decision | None:
        """The answer asked ahead, if it holds for this question. `None`: ask as usual."""
        task, asked, field = self._task, self._asked, self._field
        self._task = None
        if task is None or asked is None or field is None:
            return None
        same = (
            req.question == asked.question
            and req.language == asked.language
            and req.settings == asked.settings
            and req.guide == asked.guide
            and only_typed(asked.snapshot, req.snapshot, field)
        )
        if not same:
            task.cancel()
            log.info("point: the step asked ahead doesn't fit this screen")
            return None
        try:
            found = await asyncio.wait_for(task, wait)
        except Exception:
            log.info("point: no step asked ahead in time")
            return None
        return self._on_screen(found, asked.snapshot, req.snapshot, field)

    def _on_screen(
        self, found: Decision, before: Snapshot, now: Snapshot, field: Candidate
    ) -> Decision | None:
        """The same decision with the numbers of the new screen."""
        if found.action != "point" or found.target is None or found.risk or found.less_sure:
            return None
        old = next((c for c in before.candidates if c.id == found.target.id), None)
        if old is None or old.id == field.id or not old.enabled:
            return None
        new = [c for c in now.candidates if _key(c) == _key(old)]
        if len(new) != 1:
            return None
        log.info("point: used the step asked ahead")
        return replace(found, target=replace(found.target, id=new[0].id))

    def drop(self) -> None:
        if self._task is not None:
            self._task.cancel()
            self._task = None


def _key(c: Candidate) -> tuple[str, str, Rect, bool, bool, str | None]:
    return (c.control_type, c.name, c.rect, c.enabled, c.masked, c.value)


def only_typed(before: Snapshot, now: Snapshot, field: Candidate) -> bool:
    """Whether the screen is the same but for the text in this field, which isn't empty."""
    if now.status not in READABLE or before.window != now.window:
        return False
    if (before.process, before.module) != (now.process, now.module):
        return False

    def rest(snap: Snapshot) -> tuple[list[Candidate], list[Candidate]]:
        """What shows the typed text (the field, its inner box, words read in it), and
        everything else."""
        inside = [c for c in snap.candidates if c.rect.fraction_inside(field.rect) >= 0.9]
        return inside, [c for c in snap.candidates if c not in inside]

    typed, others = rest(now)
    at = [c for c in typed if (c.control_type, c.rect) == (field.control_type, field.rect)]
    if len(at) != 1 or not at[0].enabled or not (at[0].value or "").strip():
        return False
    was = sorted(map(repr, map(_key, rest(before)[1])))
    return was == sorted(map(repr, map(_key, others)))


__all__ = ["StepAhead", "only_typed"]
