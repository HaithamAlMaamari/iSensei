"""Answering from a recorded lesson, before the models answer on their own.

1. Only lessons for the app in front are considered.
2. Both models must pick the same lesson from a short list (text only). With no
   checker configured, the picker must be highly confident. A checker that fails
   means no lesson answer: iSensei never relies on one model.
3. The current step is the latest one whose control is on screen
   (:func:`~isensei_sidecar.lessons.match.current_step`).
4. A control found by an exact, unique match on what the app reports is pointed at
   directly. Anything less goes through the normal two-model pointing rule, with the
   lesson's small picture of the control attached.

Returns ``None`` when no lesson applies, so the caller asks the models as before.
"""

from __future__ import annotations

import logging
import time
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

from isensei_sidecar.lessons.format import Lesson, Step
from isensei_sidecar.lessons.library import Library
from isensei_sidecar.lessons.match import (
    LessonPick,
    current_step,
    lesson_request,
    parse_lesson_reply,
    shortlist,
    step_question,
)
from isensei_sidecar.point import marks
from isensei_sidecar.point.decide import Asker, decide
from isensei_sidecar.point.image import Bitmap, ImageError, decode_png
from isensei_sidecar.point.prompt import detect_language, risk_from_text
from isensei_sidecar.point.types import (
    READABLE,
    RISK_KINDS,
    Decision,
    Language,
    LessonStep,
    Pick,
    PointRequest,
    RiskKind,
    Round,
    Target,
)

log = logging.getLogger(__name__)

PROGRESS_TTL_S = 600.0  # a step pointed at longer ago than this no longer counts
MAX_STEP_IMAGE_BYTES = 512 * 1024


@dataclass
class Lessons:
    """The lesson library plus where each person is in each lesson (memory only)."""

    library: Library = field(default_factory=Library)
    clock: Callable[[], float] = time.monotonic
    _progress: dict[str, tuple[int, float]] = field(default_factory=dict)

    def last_step(self, lesson_id: str) -> int | None:
        entry = self._progress.get(lesson_id)
        if entry is None or self.clock() - entry[1] > PROGRESS_TTL_S:
            return None
        return entry[0]

    def remember(self, lesson_id: str, step: int) -> None:
        self._progress[lesson_id] = (step, self.clock())

    async def answer(self, brain: Asker, req: PointRequest) -> Decision | None:
        snap = req.snapshot
        if snap.status not in READABLE:
            return None
        lessons = self.library.for_app(snap.process)
        if not lessons:
            return None
        short = shortlist(req.question, lessons)
        if not short:
            return None
        roles = brain.config.roles
        picker = req.settings.picker
        if picker not in roles:
            return None
        checker = req.settings.checker if req.settings.checker in roles else None
        language = req.language or detect_language(req.question)

        asked = [picker] + ([checker] if checker else [])
        outcomes = await brain.ask_roles(asked, lesson_request(req.question, short))
        ids = {x.id for x in short}
        picks: dict[str, LessonPick] = {}
        meta: list[Pick] = []
        for o in outcomes:
            if o.result is None:
                code = o.error.code if o.error else "bad_response"
                picks[o.role] = LessonPick(o.role, error=code)
                meta.append(Pick(role=o.role, error=code))
                continue
            picks[o.role] = parse_lesson_reply(o.role, o.result.text, ids)
            r = o.result
            meta.append(
                Pick(
                    role=o.role,
                    model=r.model,
                    confidence=picks[o.role].confidence,
                    error=picks[o.role].error,
                    latency_ms=r.latency_ms,
                    input_tokens=r.usage.input_tokens,
                    output_tokens=r.usage.output_tokens,
                    cache_read_tokens=r.usage.cache_read_tokens,
                    cache_write_tokens=r.usage.cache_write_tokens,
                )
            )
        first = Round(kind="lesson", picks=tuple(meta))

        p = picks[picker]
        if p.error == "bad_reply":
            return None  # an unreadable reply picks no lesson
        if not p.ok:
            return Decision("error", language, f"picker_{p.error}", rounds=(first,))
        c = picks.get(checker) if checker else None
        if c is not None and not c.ok:
            if p.lesson is None:
                return None  # no lesson either way; the normal path reports the checker
            return Decision("not_sure", language, "checker_failed", rounds=(first,))
        if c is None:
            agreed = p.lesson if p.confidence == "high" else None
        else:
            agreed = (
                p.lesson
                if p.lesson is not None
                and p.lesson == c.lesson
                and p.confidence != "low"
                and c.confidence != "low"
                else None
            )
        if agreed is None:
            log.info(
                "lessons: no agreed lesson (%s)",
                ",".join(f"{k}={v.lesson}" for k, v in picks.items()),
            )
            return None
        lesson = next(x for x in short if x.id == agreed)
        return await self._step(brain, req, lesson, language, first)

    async def _step(
        self, brain: Asker, req: PointRequest, lesson: Lesson, language: Language, first: Round
    ) -> Decision:
        cands = tuple(c for c in req.snapshot.candidates if marks.visible(req.snapshot, c))
        idx, found = current_step(lesson, cands, self.last_step(lesson.id))
        step = lesson.steps[idx]
        ref = LessonStep(lesson.id, lesson.title_in(language), idx + 1, len(lesson.steps))
        words = step.text(language)
        common = {"source": "lesson", "best_guess": False, "lesson": ref}

        if step.target is None:
            # A shortcut key: nothing to point at, the words are the answer.
            self.remember(lesson.id, idx)
            return Decision(
                "none",
                language,
                "lesson_say",
                explanation=words,
                risk=_risk(step, ""),
                rounds=(first,),
                **common,  # type: ignore[arg-type]
            )

        match = found[idx]
        if match.found == "exact" and match.candidate is not None:
            c = match.candidate
            self.remember(lesson.id, idx)
            log.info("lessons: %s step %d exact match", lesson.id, idx + 1)
            return Decision(
                "point",
                language,
                "lesson_exact",
                target=Target(c.id, c.name, c.control_type, c.rect, c.enabled),
                explanation=words,
                risk=_risk(step, c.name),
                rounds=(first,),
                **common,  # type: ignore[arg-type]
            )

        # Not an exact match: the models find it, under the usual agreement rule.
        sub = PointRequest(
            question=step_question(step, language),
            snapshot=req.snapshot,
            language=language,
            settings=req.settings,
            reference=_step_image(lesson, step),
        )
        d = await decide(brain, sub)
        rounds = (first, *d.rounds)
        if d.action == "point" and d.target is not None:
            self.remember(lesson.id, idx)
            return Decision(
                "point",
                language,
                f"lesson_{d.reason}",
                target=d.target,
                explanation=words,
                risk=_risk(step, d.target.name, d.risk),
                less_sure=d.less_sure,
                rounds=rounds,
                **common,  # type: ignore[arg-type]
            )
        if d.action == "none":
            return Decision(
                "none",
                language,
                "lesson_not_on_screen",
                explanation=words,
                risk=_risk(step, ""),
                rounds=rounds,
                **common,  # type: ignore[arg-type]
            )
        # not_sure, cannot_see, error: keep the reason (it drives the wording and
        # "Open setup"), and still give the step's words.
        return Decision(
            d.action,
            language,
            d.reason,
            explanation=words if d.action == "not_sure" else "",
            risk=_risk(step, ""),
            alternatives=d.alternatives,
            rounds=rounds,
            **common,  # type: ignore[arg-type]
        )


def _risk(step: Step, name: str, extra: tuple[RiskKind, ...] = ()) -> tuple[RiskKind, ...]:
    found = set(step.risk) | set(extra) | set(risk_from_text(name))
    return tuple(k for k in RISK_KINDS if k in found)


def _step_image(lesson: Lesson, step: Step) -> Bitmap | None:
    path: Path | None = lesson.image_path(step)
    if path is None:
        return None
    try:
        if path.stat().st_size > MAX_STEP_IMAGE_BYTES:
            return None
        return decode_png(path.read_bytes())
    except (OSError, ImageError, ValueError):
        log.warning("lessons: %s: step picture unreadable", lesson.id)
        return None
