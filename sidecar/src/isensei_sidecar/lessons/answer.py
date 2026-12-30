"""Answering from a recorded lesson, before the models answer on their own.

1. Only lessons for the app in front are considered (same process, and same module for
   a process that runs several apps, such as LibreOffice).
2. Both models must pick the same lesson from a short list (text only). With no
   checker configured there is no lesson answer, and a checker that fails means
   "not sure": iSensei never relies on one model.
3. The current step is proposed locally
   (:func:`~isensei_sidecar.lessons.match.current_step`). When the app is in another
   language than the lesson no name matches, so both models are asked, in text only,
   which step the person is on. If they don't agree, the local proposal stands.
4. Both models must then agree on the step's control under the normal pointing rule,
   with the lesson's small picture attached, and they are asked to answer "none" when
   the step does not fit the question on this screen (wrong tab, wrong dialog, an
   earlier step not done). Pointing at an exact, unique match without the models is a
   setting (``lesson_exact``), off by default, kept so the bench can measure it.

In a step-by-step guide the lesson is chosen once, on the first step. After that each
request says which of its steps the person has done, and step 4 runs on the next one.
After the last step both models say whether the task is finished.

Returns ``None`` when no lesson applies, so the caller asks the models as before.
:meth:`Lessons.trace` gives the same answer plus why no lesson applied and what each
model picked, for the test bench.
"""

from __future__ import annotations

import logging
import time
from collections.abc import Callable
from dataclasses import dataclass, field, replace
from pathlib import Path

from isensei_sidecar.lessons.format import Lesson, Step
from isensei_sidecar.lessons.library import Library
from isensei_sidecar.lessons.match import (
    LessonPick,
    StepPick,
    current_step,
    lesson_request,
    needs_step_question,
    next_step,
    parse_lesson_reply,
    parse_step_reply,
    shortlist,
    step_question,
    step_request,
)
from isensei_sidecar.point import marks
from isensei_sidecar.point.decide import Asker, decide
from isensei_sidecar.point.image import Bitmap, ImageError, decode_png
from isensei_sidecar.point.prompt import detect_language, risk_from_text
from isensei_sidecar.point.types import (
    READABLE,
    RISK_KINDS,
    Candidate,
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


@dataclass(frozen=True)
class LessonAnswer:
    """A lesson answer with its trace. ``decision`` is None when no lesson applies;
    ``why`` then says which check stopped it, and ``pick`` holds the lesson round when
    the models were asked."""

    decision: Decision | None
    why: str = ""
    pick: Round | None = None


@dataclass
class Lessons:
    """The lesson library plus where each person is in each lesson (memory only)."""

    library: Library = field(default_factory=Library)
    clock: Callable[[], float] = time.monotonic
    # (lesson id, app module) -> (step pointed at, when)
    _progress: dict[tuple[str, str], tuple[int, float]] = field(default_factory=dict)

    def last_step(self, lesson_id: str, app: str = "") -> int | None:
        entry = self._progress.get((lesson_id, app.casefold()))
        if entry is None or self.clock() - entry[1] > PROGRESS_TTL_S:
            return None
        return entry[0]

    def remember(self, lesson_id: str, step: int, app: str = "") -> None:
        self._progress[(lesson_id, app.casefold())] = (step, self.clock())

    async def answer(self, brain: Asker, req: PointRequest) -> Decision | None:
        return (await self.trace(brain, req)).decision

    async def trace(self, brain: Asker, req: PointRequest) -> LessonAnswer:
        snap = req.snapshot
        if snap.status not in READABLE:
            return LessonAnswer(None, "unreadable")
        lessons = self.library.for_app(snap.process, snap.module)
        if req.guide is not None:
            return await self._guide(brain, req, lessons)
        if not lessons:
            return LessonAnswer(None, "no_lessons_for_app")
        short = shortlist(req.question, lessons)
        if not short:
            return LessonAnswer(None, "no_shortlist")
        roles = brain.config.roles
        picker = req.settings.picker
        if picker not in roles:
            return LessonAnswer(None, "no_picker")
        checker = req.settings.checker if req.settings.checker in roles else None
        if checker is None:
            return LessonAnswer(None, "no_checker")  # one model is never enough
        language = req.language or detect_language(req.question)

        outcomes = await brain.ask_roles(
            [picker, checker], lesson_request(req.question, short, snap.app)
        )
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
                    lesson=picks[o.role].lesson,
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
            return LessonAnswer(None, "picker_bad_reply", first)  # picks no lesson
        if not p.ok:
            return LessonAnswer(
                Decision("error", language, f"picker_{p.error}", rounds=(first,)), pick=first
            )
        c = picks[checker]
        if not c.ok:
            if p.lesson is None:
                # No lesson either way; the normal path reports the checker.
                return LessonAnswer(None, "no_lesson_checker_failed", first)
            return LessonAnswer(
                Decision("not_sure", language, "checker_failed", rounds=(first,)), pick=first
            )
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
            return LessonAnswer(None, "no_agreed_lesson", first)
        lesson = next(x for x in short if x.id == agreed)
        return LessonAnswer(await self._step(brain, req, lesson, language, first), pick=first)

    async def _guide(self, brain: Asker, req: PointRequest, lessons: list[Lesson]) -> LessonAnswer:
        """The next step of the lesson this guide follows. No lesson search: a guide that
        started without one goes on without one."""
        guide = req.guide
        lesson = next((x for x in lessons if guide and x.id == guide.lesson), None)
        if guide is None or lesson is None:
            return LessonAnswer(None, "guide_without_lesson")
        roles = brain.config.roles
        if req.settings.picker not in roles:
            return LessonAnswer(None, "no_picker")
        if req.settings.checker not in roles:
            return LessonAnswer(None, "no_checker")
        language = req.language or detect_language(req.question)
        if guide.lesson_step < len(lesson.steps):
            return LessonAnswer(await self._step(brain, req, lesson, language))
        d = await decide(brain, req)
        if not d.done:
            # Something is left that the lesson doesn't have: the models' own answer.
            return LessonAnswer(d)
        n = len(lesson.steps)
        ref = LessonStep(lesson.id, lesson.title_in(language), n, n)
        return LessonAnswer(replace(d, source="lesson", best_guess=False, lesson=ref))

    async def _ask_step(
        self,
        brain: Asker,
        req: PointRequest,
        lesson: Lesson,
        cands: tuple[Candidate, ...],
        last: int | None,
    ) -> tuple[int | None, Round]:
        """The step both models say the person is on, or None when they don't agree. Only
        a proposal, as the local one: both must still find the step's control."""
        roles = [r for r in (req.settings.picker, req.settings.checker) if r is not None]
        outcomes = await brain.ask_roles(roles, step_request(lesson, req.question, cands, last))
        picks: list[StepPick] = []
        meta: list[Pick] = []
        for o in outcomes:
            if o.result is None:
                code = o.error.code if o.error else "bad_response"
                picks.append(StepPick(error=code))
                meta.append(Pick(role=o.role, error=code))
                continue
            pick = parse_step_reply(o.result.text, len(lesson.steps))
            picks.append(pick)
            meta.append(
                Pick(
                    role=o.role,
                    model=o.result.model,
                    confidence=pick.confidence,
                    lesson_step=None if pick.step is None else pick.step + 1,
                    error=pick.error,
                    latency_ms=o.result.latency_ms,
                    input_tokens=o.result.usage.input_tokens,
                    output_tokens=o.result.usage.output_tokens,
                    cache_read_tokens=o.result.usage.cache_read_tokens,
                    cache_write_tokens=o.result.usage.cache_write_tokens,
                )
            )
        steps = {p.step for p in picks}
        sure = len(picks) == 2 and all(p.confidence != "low" for p in picks)
        agreed = steps.pop() if sure and len(steps) == 1 else None
        return agreed, Round(kind="lesson_step", picks=tuple(meta))

    async def _step(
        self,
        brain: Asker,
        req: PointRequest,
        lesson: Lesson,
        language: Language,
        first: Round | None = None,
    ) -> Decision:
        app = req.snapshot.module
        before = () if first is None else (first,)
        cands = tuple(c for c in req.snapshot.candidates if marks.visible(req.snapshot, c))
        if req.guide is not None:
            idx, found = next_step(lesson, cands, req.guide.lesson_step)
        else:
            last = self.last_step(lesson.id, app)
            idx, found = current_step(lesson, cands, last)
            if needs_step_question(lesson, cands, found):
                agreed, asked = await self._ask_step(brain, req, lesson, cands, last)
                before = (*before, asked)
                if agreed is not None:
                    idx = agreed
        step = lesson.steps[idx]
        ref = LessonStep(lesson.id, lesson.title_in(language), idx + 1, len(lesson.steps))
        words = step.text(language)
        common = {"source": "lesson", "best_guess": False, "lesson": ref}
        in_words = {**common, "step_in_words": bool(words)}

        if step.target is None:
            # A shortcut key: nothing to point at, the words are the answer.
            self.remember(lesson.id, idx, app)
            return Decision(
                "none",
                language,
                "lesson_say",
                explanation=words,
                risk=_risk(step, ""),
                rounds=before,
                **in_words,  # type: ignore[arg-type]
            )

        match = found[idx]
        if req.settings.lesson_exact and match.found == "exact" and match.candidate is not None:
            c = match.candidate
            self.remember(lesson.id, idx, app)
            log.info("lessons: %s step %d exact match", lesson.id, idx + 1)
            return Decision(
                "point",
                language,
                "lesson_exact",
                target=Target(c.id, c.name, c.control_type, c.rect, c.enabled),
                explanation=words,
                risk=_risk(step, c.name),
                rounds=before,
                **common,  # type: ignore[arg-type]
            )

        # Both models find the control and judge whether the step fits, under the usual
        # agreement rule.
        sub = PointRequest(
            question=step_question(lesson, idx, req.question, language),
            snapshot=req.snapshot,
            language=language,
            settings=req.settings,
            reference=_step_image(lesson, step),
        )
        d = await decide(brain, sub)
        rounds = (*before, *d.rounds)
        if d.action == "point" and d.target is not None and not same_kind(step, d.target):
            # Both models agreed on a control, but not one like the step's (for example
            # a tab when the step is a spinner on that tab). Pointing there while saying
            # the step's words would mislead, so say the step in words instead.
            log.info(
                "lessons: %s step %d: models picked a %s, step is a %s",
                lesson.id,
                idx + 1,
                d.target.control_type,
                step.target.control_type,
            )
            return Decision(
                "none",
                language,
                "lesson_other_control",
                explanation=words,
                risk=_risk(step, ""),
                rounds=rounds,
                **in_words,  # type: ignore[arg-type]
            )
        if d.action == "point" and d.target is not None:
            self.remember(lesson.id, idx, app)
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
                **in_words,  # type: ignore[arg-type]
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
            **{**common, "step_in_words": bool(words) and d.action == "not_sure"},  # type: ignore[arg-type]
        )


# Control types the app may report for the same control (a combo box and the edit
# inside it, a split button and its button).
_SAME_KIND = (
    frozenset({"ComboBox", "Edit"}),
    frozenset({"Spinner", "Edit"}),
    frozenset({"Button", "SplitButton"}),
    frozenset({"ListItem", "TabItem"}),
)


def same_kind(step: Step, target: Target) -> bool:
    """The models' control could be the step's control: same type, or a type the app
    reports for the same kind of control. Names are not compared: the app may be in
    another language than the lesson."""
    t = step.target
    if t is None:
        return False
    a, b = t.control_type, target.control_type
    return a == b or any(a in g and b in g for g in _SAME_KIND)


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
