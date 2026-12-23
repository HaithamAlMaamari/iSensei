"""The step after a typing step, asked while the person still types.

When a guide points at a field, the next question is known already: the same screen, the
same goal, and one more step, typing in that field. So it is asked at once, and its answer
is ready when the person stops typing. The rules for pointing are the same as always: both
models must agree, on the whole screen.

The models can't see what is typed, so each also says what the field should hold. The
answer counts only if the field holds just that, and nothing outside the field has changed
on the screen, in the list of controls or in the picture.
Otherwise, and for every answer other than a plain point, the question is asked again on
the new screen, as if nothing had been asked ahead.
"""

from __future__ import annotations

import asyncio
import logging
from dataclasses import replace

from isensei_sidecar.point.decide import Asker, decide
from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.typed_value import holds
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

# A guide ends after 5 quiet minutes, and then nobody asks for the answer any more.
KEEP_SECONDS = 300.0

# A field's frame can be drawn a few pixels outside its box when it has the focus.
FIELD_EDGE = 8

# The fields where the app waits for typing, not for one press (`takes_text` in guide.rs).
TYPING_TYPES = frozenset({"Edit", "Spinner"})


class StepAhead:
    """Holds the answer for one step of one guide: the next question uses it or drops it."""

    def __init__(self) -> None:
        self._asked: PointRequest | None = None
        self._field: Candidate | None = None
        self._task: asyncio.Task[Decision] | None = None
        self._forget: asyncio.TimerHandle | None = None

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
        self._forget = asyncio.get_running_loop().call_later(KEEP_SECONDS, self.drop)

    async def take(self, req: PointRequest, wait: float = STEP_AHEAD_SECONDS) -> Decision | None:
        """The answer asked ahead, if it holds for this question. `None`: ask as usual."""
        task, asked, field = self._task, self._asked, self._field
        self._task = None  # not cancelled by `drop`
        self.drop()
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
        typed = _field_now(now, field)
        said = [p.typed for r in found.rounds if r.kind in ("full", "runoff") for p in r.picks]
        if typed is None or not all(holds(t, typed.value, field.value) for t in said):
            log.info("point: the field doesn't hold what both models expected")
            return None
        new = [c for c in now.candidates if _key(c) == _key(old)]
        if len(new) != 1:
            return None
        log.info("point: used the step asked ahead")
        return replace(found, target=replace(found.target, id=new[0].id))

    def drop(self) -> None:
        """Forgets the question, with its picture, and stops asking."""
        if self._task is not None:
            self._task.cancel()
        if self._forget is not None:
            self._forget.cancel()
        self._task = self._asked = self._field = self._forget = None


def _key(c: Candidate) -> tuple[str, str, Rect, bool, bool, str | None]:
    return (c.control_type, c.name, c.rect, c.enabled, c.masked, c.value)


def _field_now(now: Snapshot, field: Candidate) -> Candidate | None:
    """The same field on the new screen."""
    at = [c for c in now.candidates if (c.control_type, c.rect) == (field.control_type, field.rect)]
    return at[0] if len(at) == 1 and at[0].enabled else None


def only_typed(before: Snapshot, now: Snapshot, field: Candidate) -> bool:
    """Whether the screen is the same but for the text in this field, which isn't empty."""
    return same_controls(before, now, field) and _same_picture(before, now, field.rect)


def same_controls(before: Snapshot, now: Snapshot, field: Candidate) -> bool:
    """:func:`only_typed`, going by the list of controls alone."""
    if now.status not in READABLE or before.window != now.window:
        return False
    if (before.process, before.module) != (now.process, now.module):
        return False
    typed = _field_now(now, field)
    if typed is None or not (typed.value or "").strip():
        return False

    def rest(snap: Snapshot) -> list[str]:
        """Everything but the field, its inner box and words read in it."""
        others = [c for c in snap.candidates if c.rect.fraction_inside(field.rect) < 0.9]
        return sorted(repr(_key(c)) for c in others)

    return rest(before) == rest(now)


def _same_picture(before: Snapshot, now: Snapshot, field: Rect) -> bool:
    """Ticks, colours and messages show only in the picture. No picture: can't tell."""
    a, b = before.image, now.image
    if a is None or b is None or (a.width, a.height) != (b.width, b.height):
        return False
    r = before.to_image(field).pad(FIELD_EDGE).intersection(a.rect)
    old, new, row = memoryview(a.rgba), memoryview(b.rgba), a.width * 4
    if old[: r.top * row] != new[: r.top * row] or old[r.bottom * row :] != new[r.bottom * row :]:
        return False
    for y in range(r.top * row, r.bottom * row, row):
        left, right = y + r.left * 4, y + r.right * 4
        if old[y:left] != new[y:left] or old[right : y + row] != new[right : y + row]:
            return False
    return True


__all__ = ["StepAhead", "only_typed", "same_controls"]
