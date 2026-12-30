"""The pointing decision: which numbered box to point at, or none.

Accuracy first (a wrong point is far worse than "not sure"):

1. The picker and the checker (models from different families) each pick a box on
   the full marked screenshot, independently and at the same time.
2. Both pick the same control: point at it. Two marks for one control (a combo box
   and the text box inside it, same name) count as the same. If the words to be shown
   name the control beside it instead, say "not sure".
3. Both say none: don't point. If either saw the control without a box, ask the
   raw-vision grounder (step 6).
4. They disagree: show both models only the boxes that were proposed, close up,
   and ask each again on its own. Both pick the same one, and it was first proposed
   with high confidence: point. If the picker had found no box at first, it must now be
   highly confident of the checker's. If each keeps its own box but both say the other's
   box also works (same action), point at that box under the same condition.
   Otherwise say "not sure" and name the boxes, without pointing.
5. The checker failed (no key, no credit, network): never point on the picker
   alone. Say "not sure" so the person can fix the checker. Only with no checker
   configured at all (the person chose one model) may the picker point alone, and
   then it must be highly confident and pick the same box again on a zoomed view.
6. No usable boxes, or a control the boxes missed: the grounder gives a raw point.
   It counts only if it lands on a real control, and the picker and checker then
   both confirm that control on a zoomed view with only it marked.

The first question of a guide says that the box they pick is pressed right away: one that
first needs something else selected would act on the wrong thing.

While guiding step by step (``req.guide``) both models also say whether the task is
finished. "Done" needs both to say it; if only one does, the answer is "not sure".
A person is waiting between two steps, so the checker first thinks less, where it can.
If it then agrees with the picker, that stands. If not, it is asked again with its usual
thinking, and the steps above go on from that reply. While it thinks, step 4 is already
asked with the boxes so far. That counts only if the checker stays with its box: then it is
the very question that would have been asked next.

In the grid of table sizes under Writer's Table button the pointer has to go to one square,
so both are also asked how many columns and rows the person wants (`size_grid.py`).

"Where do I change my phone number?" ends at the form, but both models tend to go on to its
first field. So when a guide is about to point at a field the person hasn't typed in, both
are asked, without a picture, whether they only wanted to get here. If both say so, the guide
is done. Otherwise, or if a reply fails or takes too long, it points at the field.
"""

from __future__ import annotations

import asyncio
import logging
import re
import unicodedata
from collections.abc import Callable, Sequence
from dataclasses import replace
from typing import Any, Protocol

from isensei_sidecar.brain.adapter import RoleOutcome
from isensei_sidecar.brain.config import can_think_less
from isensei_sidecar.brain.types import ChatRequest, ImagePart, Message, TextPart
from isensei_sidecar.point import marks
from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.prompt import (
    ARRIVAL_SCHEMA,
    ARRIVAL_SYSTEM,
    CONTAINER_TYPES,
    FIRST_STEP_TEXT,
    GROUND_SYSTEM,
    GUIDE_SCHEMA,
    REPLY_SCHEMA,
    BadReplyError,
    arrival_text,
    boxes_text,
    detect_language,
    ground_text,
    guide_text,
    matches_language,
    parse_arrival,
    parse_point,
    parse_reply,
    question_text,
    risk_from_text,
    system_prompt,
)
from isensei_sidecar.point.size_grid import (
    SIZE_SCHEMA,
    SIZE_SYSTEM,
    UNSAID,
    SizeGrid,
    opener_words,
    opens_size_grid,
    parse_size,
    size_text,
    size_words,
)
from isensei_sidecar.point.types import (
    READABLE,
    RISK_KINDS,
    Candidate,
    Decision,
    Language,
    Pick,
    PointRequest,
    RiskKind,
    Round,
    Snapshot,
    Target,
)

log = logging.getLogger(__name__)

# A person is waiting: after this long, point at the field as if it had not been asked.
ARRIVAL_SECONDS = 5.0


class _Roles(Protocol):
    @property
    def roles(self) -> dict[str, Any]: ...


class Asker(Protocol):
    """What :func:`decide` needs from the brain (``Brain`` fits; tests use fakes)."""

    @property
    def config(self) -> _Roles: ...

    async def ask_roles(self, roles: Sequence[str], request: ChatRequest) -> list[RoleOutcome]: ...


def _pick(outcome: RoleOutcome, parse: Callable[[str], dict[str, Any]]) -> Pick:
    if outcome.result is None:
        code = outcome.error.code if outcome.error else "bad_response"
        return Pick(role=outcome.role, error=code)
    res = outcome.result
    meta: dict[str, Any] = {
        "role": outcome.role,
        "model": res.model,
        "latency_ms": res.latency_ms,
        "input_tokens": res.usage.input_tokens,
        "output_tokens": res.usage.output_tokens,
        "cache_read_tokens": res.usage.cache_read_tokens,
        "cache_write_tokens": res.usage.cache_write_tokens,
    }
    try:
        reply = parse(res.text)
    except BadReplyError:
        return Pick(error="bad_reply", **meta)
    return Pick(**reply, **meta)


async def read_size(brain: Asker, roles: Sequence[str], question: str) -> tuple[Pick, ...]:
    """How many columns and rows the person wants, as each model reads the question."""
    request = ChatRequest(
        system=SIZE_SYSTEM,
        messages=(Message(role="user", parts=(TextPart(size_text(question)),)),),
        json_schema=SIZE_SCHEMA,
    )
    return tuple(_pick(o, parse_size) for o in await brain.ask_roles(roles, request))


# How long an open grid waits for a size read ahead, before everything is asked.
SIZE_AHEAD_SECONDS = 2.0


class SizeAhead:
    """Reads the size of a table while the person presses the Table button, so that its
    square shows sooner once the grid is open. Holds the answer for one step of one guide:
    the next question of any kind uses it or drops it."""

    def __init__(self) -> None:
        self._question = ""
        self._task: asyncio.Task[tuple[Pick, ...]] | None = None

    def start(self, brain: Asker, req: PointRequest, decision: Decision) -> None:
        """Called with each answer. Reads ahead only when a guide points at that button and
        both models chose it on the screen themselves."""
        self.drop()
        s = req.settings
        if not _opens_the_grid(req, decision):
            return
        if s.checker is None or s.checker not in brain.config.roles:
            return
        self._question = req.question
        self._task = asyncio.create_task(read_size(brain, [s.picker, s.checker], req.question))

    async def take(self, question: str) -> tuple[Pick, ...] | None:
        """The answer read ahead for this question. `None` when there is none in time."""
        task, self._task = self._task, None
        if task is None:
            return None
        if question != self._question:
            task.cancel()
            return None
        try:
            picks = await asyncio.wait_for(task, SIZE_AHEAD_SECONDS)
        except Exception:
            log.info("point: no size read ahead")
            return None
        return picks if all(p.size is not None for p in picks) else None

    def drop(self) -> None:
        if self._task is not None:
            self._task.cancel()
            self._task = None


def _opens_the_grid(req: PointRequest, decision: Decision) -> bool:
    """Whether a guide points at the button that opens the size grid, chosen by both models
    on the screen themselves."""
    t = decision.target
    if decision.action != "point" or t is None or not req.guiding:
        return False
    if decision.lesson or decision.doc or decision.less_sure:
        return False
    return opens_size_grid(req.snapshot, t.control_type, t.name) and not _grids(req.snapshot)


def _grids(snap: Snapshot) -> list[tuple[Candidate, SizeGrid]]:
    """The size grids that show in the window."""
    return [
        (c, sizes)
        for c in snap.candidates
        if (sizes := SizeGrid.of(c)) is not None and marks.visible(snap, c)
    ]


class _Run:
    def __init__(
        self, brain: Asker, req: PointRequest, language: Language, ahead: SizeAhead | None = None
    ) -> None:
        self.ahead = ahead
        self.sizes: tuple[Pick, ...] | None = None  # read already for this question
        self.second: Round | None = None  # the runoff, when it was asked ahead
        self.brain = brain
        self.req = req
        self.snap = req.snapshot
        self.lang = language
        self.rounds: list[Round] = []
        roles = brain.config.roles
        s = req.settings
        self.picker = s.picker
        self.checker = s.checker if s.checker and s.checker in roles else None
        self.grounder = s.grounder if s.grounder and s.grounder in roles else None
        self.by_id = {c.id: c for c in self.snap.candidates}

    # --- asking ---

    async def ask(
        self,
        kind: str,
        roles: list[str],
        view: marks.View,
        zoomed: bool,
        proposed: tuple[int, ...] = (),
        light: bool = False,
    ) -> dict[str, Pick]:
        found = await self.ask_round(kind, roles, view, zoomed, proposed, light)
        self.rounds.append(found)
        return {p.role: p for p in found.picks}

    async def ask_round(
        self,
        kind: str,
        roles: list[str],
        view: marks.View,
        zoomed: bool,
        proposed: tuple[int, ...] = (),
        light: bool = False,
    ) -> Round:
        """One question to these models. The caller adds the round if it counts."""
        # Stable parts first: the instructions, the screenshot and the box list are
        # the same for every question about this screen, so they are cached and
        # only the question at the end is new.
        parts: list[ImagePart | TextPart] = []
        if view.png_base64 is not None:
            parts.append(ImagePart(view.png_base64))
        # A guide's step is asked once: storing its screen would cost more than it saves.
        guide = self.req.guide
        parts.append(TextPart(boxes_text(view.candidates), cache=guide is None))
        if self.req.reference is not None:
            # A lesson step: how its control looked when the lesson was recorded.
            parts.append(TextPart(REFERENCE_TEXT))
            parts.append(ImagePart(self.req.reference.to_png_base64()))
        if self.req.context:
            parts.append(TextPart(self.req.context))
        parts.append(TextPart(question_text(self.req.question, self.lang, zoomed, proposed)))
        if guide is not None:
            parts.append(TextPart(guide_text(guide)))
        elif self.req.guiding:
            parts.append(TextPart(FIRST_STEP_TEXT))
        request = ChatRequest(
            system=system_prompt(self.lang),
            messages=(Message(role="user", parts=tuple(parts)),),
            json_schema=REPLY_SCHEMA if guide is None else GUIDE_SCHEMA,
            cache_system=True,
            light=(self.checker,) if light and self.checker else (),
        )
        outcomes = await self.brain.ask_roles(roles, request)
        valid = {c.id for c in view.candidates}
        picks = tuple(_pick(o, lambda text: parse_reply(text, valid)) for o in outcomes)
        return Round(kind=kind, picks=picks, candidate_ids=tuple(sorted(valid)))  # type: ignore[arg-type]

    async def runoff(self, roles: list[str], p: Pick, c: Pick) -> Round:
        """Both models again, each on its own, with only the boxes they proposed, close up."""
        proposed = tuple(b for b in (p.box, c.box) if b is not None)
        view = marks.proposal_view(self.snap, tuple(self.by_id[b] for b in proposed))
        return await self.ask_round("runoff", roles, view, zoomed=True, proposed=proposed)

    async def full_again(self, roles: list[str], p: Pick, c: Pick, view: marks.View) -> Pick:
        """The checker's answer with its usual thinking, after a quick one (`c`) that didn't
        agree with the picker. The runoff between the two boxes is asked at the same time,
        and kept for :meth:`answer` if the checker stays with its box."""
        ahead: asyncio.Task[Round] | None = None
        s = self.req.settings
        if s.ahead and s.zoom and not p.done and not c.done:
            ahead = asyncio.create_task(self.runoff(roles, p, c))
        try:
            again = (await self.ask("full", [c.role], view, zoomed=False))[c.role]
            if ahead is not None and again.ok and not again.done and again.box == c.box:
                beside = self.rounds[-1].latency_ms
                second = await ahead
                self.second = replace(second, overlap_ms=min(beside, second.latency_ms))
        finally:
            if ahead is not None:
                ahead.cancel()
        return again

    # --- results ---

    def decision(self, action: str, reason: str, **kw: Any) -> Decision:
        d = Decision(
            action=action,  # type: ignore[arg-type]
            language=self.lang,
            reason=reason,
            rounds=tuple(self.rounds),
            **kw,
        )
        log.info(
            "point: action=%s reason=%s rounds=%s target=%s",
            d.action,
            d.reason,
            ",".join(r.kind for r in d.rounds),
            d.target.id if d.target else None,
        )
        return d

    def explanation(self, picks: Sequence[Pick], box: int | None) -> str:
        """The first answer from a model that agreed, in the question's language."""
        for p in picks:
            if p.ok and p.box == box and matches_language(p.answer, self.lang):
                return p.answer
        return ""

    def risk(self, picks: Sequence[Pick], target_name: str) -> tuple[RiskKind, ...]:
        found: set[RiskKind] = set(risk_from_text(self.req.question, target_name))
        for p in picks:
            found.update(p.risk)
        return tuple(k for k in RISK_KINDS if k in found)

    def point(
        self, c: Candidate, picks: Sequence[Pick], reason: str, less_sure: bool = False
    ) -> Decision:
        if any(q.role == self.picker and q.confidence == "low" for q in picks):
            # Agreement needs the picker to mean it: in a runoff, a picker that first
            # said "none" can give way to the checker's proposal with low confidence
            # ("translate this cell to Japanese" -> Tools). Low is not agreement.
            return self.not_sure("picker_unsure")
        if (
            c.control_type in CONTAINER_TYPES
            and not SizeGrid.of(c)
            and not any(
                q.role == self.picker
                and q.box is not None
                and q.confidence == "high"
                and self.same_control(q.box, c.id)
                for q in self.all_picks()
            )
        ):
            # A container (the sheet, a pane, a list) is rarely the control itself:
            # both models settling on one usually means neither found the real
            # control. Only point at one when the picker was sure of it.
            return self.not_sure("container_unsure")
        if self.crosses_another_field(c):
            # Some apps report a text box where another one is drawn (LibreOffice's
            # Arabic Page dialog puts the margin boxes on top of Page layout). Two
            # fields never overlap on screen, so the pointer could land on the
            # wrong one: say so rather than point.
            return self.not_sure("unclear_position")
        words = self.explanation(picks, c.id)
        if self.names_a_neighbour(words, c):
            # In a list or a row of tabs a model can mean one entry and give the number
            # of the next ("Click Header" with Footer's number).
            return self.not_sure("words_name_another")
        target = Target(c.id, c.name, c.control_type, c.rect, c.enabled)
        return self.decision(
            "point",
            reason,
            target=target,
            explanation=words,
            risk=self.risk(picks, c.name),
            less_sure=less_sure,
        )

    def names_a_neighbour(self, words: str, c: Candidate) -> bool:
        """True if the first sentence names another control of the same kind in the same
        place, and no part of the words names `c`."""
        own = [w for w in _plain(c.name).split() if len(w) > 2]
        said = _plain(words)
        # Also inside a longer word: Arabic joins "in" and "the" to the name.
        if not own or not c.containers or any(w in said for w in own):
            return False
        first = f" {_plain(_SENTENCE_END.split(words, maxsplit=1)[0])} "
        return any(
            f" {name} " in first
            for d in self.by_id.values()
            if d.control_type == c.control_type and d.containers == c.containers
            # A one-letter name is also a word: "A" in "a cell".
            if len(name := _plain(d.name)) > 2
        )

    def crosses_another_field(self, c: Candidate) -> bool:
        """True if `c` is a field whose box partly covers another field's box."""
        if c.control_type not in FIELD_TYPES:
            return False
        for d in self.by_id.values():
            if d.id == c.id or d.control_type not in FIELD_TYPES or not d.actionable:
                continue
            if self.same_control(c.id, d.id):
                continue
            small = min(c.rect.area, d.rect.area)
            shared = c.rect.intersection(d.rect).area
            nested = max(c.rect.fraction_inside(d.rect), d.rect.fraction_inside(c.rect))
            if small and shared / small >= 0.2 and nested < 0.9:
                return True
        return False

    def alternatives(self, boxes: Sequence[int | None]) -> tuple[dict[str, Any], ...]:
        seen: list[int] = []
        for b in boxes:
            if b is not None and b not in seen and b in self.by_id:
                seen.append(b)
        return tuple(self.by_id[b].brief() for b in seen)

    def all_picks(self) -> list[Pick]:
        """Every pick, latest round first."""
        return [p for r in reversed(self.rounds) for p in r.picks]

    def not_sure(self, reason: str) -> Decision:
        boxes = [p.box for p in self.all_picks() if p.ok]
        return self.decision("not_sure", reason, alternatives=self.alternatives(boxes))

    # --- the flow ---

    async def run(self) -> Decision:
        if self.ahead is not None and _grids(self.snap):
            self.sizes = await self.ahead.take(self.req.question)
        if (quick := await self.opened_grid()) is not None:
            return quick
        decision = await self.answer()
        grid = self.by_id.get(decision.target.id) if decision.target else None
        if decision.action == "point" and grid is not None and (sizes := SizeGrid.of(grid)):
            return await self.square(decision, grid, sizes)
        if _opens_the_grid(self.req, decision):
            # The models can't see what the press opens, and often name a window instead.
            return replace(decision, explanation=opener_words(self.lang))
        field = self.new_field(decision)
        return decision if field is None else await self.arrival(decision, field)

    async def opened_grid(self) -> Decision | None:
        """The square, when the last step was the button that opened this grid. Both models
        chose that button for this goal and both read the same size in it, so there is
        nothing left to ask about the screen, and the person doesn't wait for it. With no
        number given the grid may not be what they need: the whole screen is asked about."""
        guide, grids = self.req.guide, _grids(self.snap)
        if guide is None or guide.lesson or guide.doc_file:
            return None
        if self.sizes is None or self.snap.status not in READABLE or len(grids) != 1:
            return None
        last, (grid, sizes) = guide.steps[-1], grids[0]
        if not opens_size_grid(self.snap, last.control_type, last.name):
            return None
        if _norm(last.name) != _norm(grid.name) or self.sizes[0].size in (None, (None, None)):
            return None
        target = Target(grid.id, grid.name, grid.control_type, grid.rect, grid.enabled)
        found = await self.square(self.decision("point", "opened_grid", target=target), grid, sizes)
        if found.action == "point":
            return found
        self.rounds.clear()
        return None

    async def square(self, decision: Decision, grid: Candidate, sizes: SizeGrid) -> Decision:
        """The one square to press in a grid of table sizes. Both must read the same size
        in the question; a size that isn't on the grid can't be pointed at."""
        roles = [self.picker] + ([self.checker] if self.checker else [])
        picks = self.sizes or await read_size(self.brain, roles, self.req.question)
        self.rounds.append(Round(kind="size", picks=picks))
        size = picks[0].size
        # Both saying that no number was given leaves no doubt about a number.
        unsaid = size == (None, None)
        if size is None or any(
            q.size != size or (q.confidence == "low" and not unsaid) for q in picks
        ):
            return self.not_sure("size_unclear")
        columns, rows = (n or UNSAID for n in size)
        if columns > sizes.columns or rows > sizes.rows:
            return self.not_sure("size_too_big")
        assert decision.target is not None  # noqa: S101 - the grid itself
        return replace(
            decision,
            target=replace(decision.target, rect=sizes.square(grid.rect, columns, rows)),
            explanation=size_words(self.lang, columns, rows, None not in size),
            rounds=tuple(self.rounds),
        )

    def new_field(self, decision: Decision) -> Candidate | None:
        """The field a guide is about to point at, if the person hasn't typed in it. What it
        holds says nothing: a form can open filled in. A recorded lesson or a page says
        itself where it ends, and the first question of a guide has no guide yet."""
        guide = self.req.guide
        if guide is None or guide.is_task or guide.lesson or guide.doc_file:
            return None
        if self.checker is None or decision.action != "point" or decision.target is None:
            return None
        c = self.by_id.get(decision.target.id)
        if c is None:
            return None  # found by the grounder on a control without a number
        typed_in = {(s.control_type, _norm(s.name)) for s in guide.steps if s.typed}
        if c.control_type not in FIELD_TYPES or not c.enabled:
            return None
        return None if (c.control_type, _norm(c.name)) in typed_in else c

    async def arrival(self, decision: Decision, field: Candidate) -> Decision:
        """Whether getting to this field was all the person asked for."""
        guide = self.req.guide
        assert guide is not None and self.checker is not None  # noqa: S101 - see new_field
        around = tuple(c for c in self.snap.candidates if marks.visible(self.snap, c))
        text = arrival_text(self.req.question, guide, field, around)
        request = ChatRequest(
            system=ARRIVAL_SYSTEM,
            messages=(Message(role="user", parts=(TextPart(text),)),),
            json_schema=ARRIVAL_SCHEMA,
            light=(self.checker,) if can_think_less(self.brain.config.roles[self.checker]) else (),
        )
        try:
            async with asyncio.timeout(ARRIVAL_SECONDS):
                outcomes = await self.brain.ask_roles([self.picker, self.checker], request)
        except TimeoutError:
            waited = round(ARRIVAL_SECONDS * 1000)
            picks = tuple(
                Pick(role=r, error="timeout", latency_ms=waited)
                for r in (self.picker, self.checker)
            )
        else:
            picks = tuple(_pick(o, parse_arrival) for o in outcomes)
        self.rounds.append(Round(kind="arrival", picks=picks))
        if all(q.ok and q.done and q.confidence != "low" for q in picks):
            # The app names the field in its own words, so it needs none from the models.
            return self.decision("none", "arrived", target=decision.target, done=True)
        is_task = all(q.goal == "task" for q in picks)
        return replace(decision, rounds=tuple(self.rounds), is_task=is_task)

    async def answer(self) -> Decision:
        if self.snap.status not in READABLE:
            return self.decision("cannot_see", f"window_{self.snap.status}")
        if self.picker not in self.brain.config.roles:
            return self.decision("error", "no_picker")
        cands = tuple(c for c in self.snap.candidates if marks.visible(self.snap, c))
        if not cands:
            return await self.ground("no_candidates")

        roles = [self.picker] + ([self.checker] if self.checker else [])
        view = marks.full_view(self.snap, cands)
        # The checker answers sooner when it thinks less. Its quick answer only counts when
        # it agrees with the picker; otherwise it is asked again in full. Lesson steps and
        # company docs keep the full question: they have their own test sets.
        light = (
            self.checker is not None
            and can_think_less(self.brain.config.roles[self.checker])
            and (
                self.req.guide is not None or (self.req.reference is None and not self.req.context)
            )
        )
        first = await self.ask("full", roles, view, zoomed=False, light=light)
        p = first[self.picker]
        c = first.get(self.checker) if self.checker else None
        if light and c is not None and p.ok and c.ok and not self.agree(p, c):
            c = await self.full_again(roles, p, c, view)

        if not p.ok:
            # Never fall back to the checker alone: it is the weaker model by design.
            return self.decision("error", f"picker_{p.error}")
        if c is not None and not c.ok:
            # Two models must agree before it points. Not pointing is always safe.
            if p.box is None and not p.unmarked_visible:
                return self.decision(
                    "none", "checker_failed_none", explanation=self.explanation([p], None)
                )
            return self.not_sure("checker_failed")
        if self.req.guide is not None and (p.done or (c is not None and c.done)):
            return self.finished(p, c)
        if c is None:
            return await self.single(p, cands)

        if p.box is not None and c.box is not None and self.same_control(p.box, c.box):
            reason = "agreed" if p.box == c.box else "agreed_same_control"
            return self.point(self.by_id[p.box], [p, c], reason)
        if p.box is None and c.box is None:
            if p.unmarked_visible or c.unmarked_visible:
                return await self.ground("unmarked")
            return self.decision(
                "none",
                "both_none",
                explanation=self.explanation([p, c], None),
                step_in_words=p.step_in_words and c.step_in_words,
            )
        if not self.req.settings.zoom:
            return self.not_sure("disagree")

        # They disagree. Show both models only the proposed boxes, close up, and ask
        # each again on its own. Point only if both now pick the same one.
        runoff = self.second or await self.runoff(roles, p, c)
        self.rounds.append(runoff)
        second = {q.role: q for q in runoff.picks}

        def confident(box: int) -> bool:
            # The box they settle on must have been first proposed with high
            # confidence: the picker's medium-confidence picks were wrong about half
            # the time on the first PC run, so they must not win by persuasion.
            return any(
                q.box is not None and q.confidence == "high" and self.same_control(q.box, box)
                for q in (p, c)
            )

        p2, c2 = second[self.picker], second[c.role]
        if p.box is None and p2.ok and p2.box is not None and p2.confidence != "high":
            # It found nothing on the whole screen and only gives way to the checker. Such
            # points were wrong about half the time in the test runs, and never at high confidence.
            return self.not_sure("picker_unsure")
        if (
            p2.ok
            and c2.ok
            and p2.box is not None
            and c2.box is not None
            and self.same_control(p2.box, c2.box)
            and confident(p2.box)
        ):
            return self.point(self.by_id[p2.box], [p2, c2], "agreed_after_runoff")
        # Same action, different boxes: each model picked its own, but both say the
        # other one works too (a toolbar button and the menu that leads to it).
        if p2.ok and c2.ok and p2.box is not None and c2.box is not None:
            for x in (p2.box, c2.box):  # the picker's choice first
                if self.endorses(p2, x) and self.endorses(c2, x) and confident(x):
                    return self.point(self.by_id[x], [p2, c2], "agreed_same_action")
        return self.not_sure("disagree")

    def agree(self, p: Pick, c: Pick) -> bool:
        """Both say the same: finished, no box, or the same control."""
        if p.done != c.done:
            return False
        if p.box is None or c.box is None:
            return p.box == c.box
        return self.same_control(p.box, c.box)

    def finished(self, p: Pick, c: Pick | None) -> Decision:
        """At least one model says the task is done. Telling someone they have finished
        when they have not is a wrong answer, so both must say it, with nothing left to
        press."""
        picks = [p] if c is None else [p, c]
        if len(picks) == 2 and all(
            q.done and q.box is None and not q.unmarked_visible and q.confidence != "low"
            for q in picks
        ):
            return self.decision(
                "none", "done", explanation=self.explanation(picks, None), done=True
            )
        return self.not_sure("done_unsure")

    def endorses(self, pick: Pick, box: int) -> bool:
        if pick.box is not None and self.same_control(pick.box, box):
            return True
        return any(self.same_control(b, box) for b in pick.also_ok)

    def same_control(self, a: int, b: int) -> bool:
        """Two marks for one control, e.g. a combo box and the text box inside it:
        same name, not a container, one (nearly) inside the other."""
        if a == b:
            return True
        ca, cb = self.by_id.get(a), self.by_id.get(b)
        if ca is None or cb is None:
            return False
        if ca.control_type in CONTAINER_TYPES or cb.control_type in CONTAINER_TYPES:
            return False
        name_a, name_b = _norm(ca.name), _norm(cb.name)
        if not name_a or name_a != name_b:
            return False
        small, big = sorted((ca, cb), key=lambda c: c.rect.area)
        return small.rect.fraction_inside(big.rect) >= 0.9

    async def single(self, p: Pick, cands: tuple[Candidate, ...]) -> Decision:
        """No checker configured (the person chose one model): stricter rule."""
        why = "single"
        if p.box is None:
            if p.unmarked_visible:
                return await self.ground("unmarked")
            return self.decision("none", f"{why}_none", explanation=self.explanation([p], None))
        if p.confidence != "high" or not self.req.settings.zoom:
            return self.not_sure(f"{why}_low_confidence")
        view = marks.zoom_view(self.snap, cands, [self.by_id[p.box].rect])
        if view is None:
            return self.not_sure(f"{why}_no_zoom")
        again = (await self.ask("zoom", [self.picker], view, zoomed=True))[self.picker]
        if again.ok and again.box == p.box and again.confidence == "high":
            return self.point(self.by_id[p.box], [again, p], f"{why}_confirmed")
        return self.not_sure(f"{why}_not_confirmed")

    async def ground(self, why: str) -> Decision:
        """Raw-vision fallback. Counts only on a real control, confirmed by the
        picker and the checker."""
        if self.grounder is None or self.snap.image is None:
            return self.not_sure(why)
        img = self.snap.image
        request = ChatRequest(
            system=GROUND_SYSTEM,
            messages=(
                Message(
                    role="user",
                    parts=(
                        ImagePart(img.to_png_base64()),
                        TextPart(ground_text(self.req.question)),
                    ),
                ),
            ),
        )
        (outcome,) = await self.brain.ask_roles([self.grounder], request)
        pick = _pick_point(outcome)
        frac = pick[1]
        point = None
        if frac is not None:
            point = (
                self.snap.window.left + min(img.width - 1, int(frac[0] * img.width)),
                self.snap.window.top + min(img.height - 1, int(frac[1] * img.height)),
            )
        self.rounds.append(Round(kind="ground", picks=(pick[0],), point=point))
        if point is None:
            return self.not_sure(f"{why}_ground_none")

        hit = self.landing(point)
        if hit is None:
            return self.not_sure(f"{why}_ground_off_target")
        # Shown alone under its own number (1 for a control that had no mark).
        mark = hit.id or 1
        stand_in = Candidate(id=mark, control_type=hit.control_type, name=hit.name, rect=hit.rect)
        view = marks.single_mark_view(self.snap, stand_in)
        if view is None:
            return self.not_sure(f"{why}_ground_off_target")
        roles = [self.picker] + ([self.checker] if self.checker else [])
        picks = await self.ask("verify", roles, view, zoomed=True)
        ok = all(q.ok and q.box == mark for q in picks.values())
        if self.checker is None:
            ok = ok and picks[self.picker].confidence == "high"
        if not ok:
            return self.not_sure(f"{why}_ground_not_confirmed")
        target = Target(hit.id, hit.name, hit.control_type, hit.rect, hit.enabled)
        ordered = [picks[r] for r in roles]
        return self.decision(
            "point",
            f"{why}_ground_confirmed",
            target=target,
            explanation=self.explanation(ordered, mark),
            risk=self.risk(ordered, hit.name),
            less_sure=True,
        )

    def landing(self, point: tuple[int, int]) -> Candidate | None:
        """The smallest real control under the point: a numbered candidate if one
        holds it, else any UI Automation element or OCR line."""
        x, y = point
        best: Candidate | None = None
        for c in self.snap.candidates:
            if c.rect.contains_point(x, y) and (best is None or c.rect.area < best.rect.area):
                best = c
        if best is not None:
            return best
        area_cap = max(1, self.snap.window.area // 4)  # the window itself or a pane is no target
        for ctl in self.snap.controls:
            r = ctl.rect
            if r.contains_point(x, y) and 0 < r.area <= area_cap:
                if best is None or r.area < best.rect.area:
                    best = Candidate(id=0, control_type=ctl.control_type, name=ctl.name, rect=r)
        return best


REFERENCE_TEXT = (
    "The next picture is not the screen. It is a small picture of the control being "
    "looked for, taken when a lesson was recorded. Colours, language and size may differ."
)

# Controls a person types into or picks a value in. On screen they never overlap.
FIELD_TYPES = frozenset({"Edit", "Spinner", "ComboBox"})


def _norm(name: str) -> str:
    return " ".join(name.split()).casefold()


_SENTENCE_END = re.compile(r"(?<=[.!?؟])\s")


def _plain(text: str) -> str:
    """Only the words, for looking up a name in a sentence: without case, punctuation,
    invisible signs, Arabic vowel marks and the hamza on an alef."""
    kept = "".join(
        ch
        for ch in unicodedata.normalize("NFKC", text).casefold()
        if unicodedata.category(ch) not in ("Cf", "Mn") and ch != "&"
    )
    return " ".join(re.sub(r"[^\w]+", " ", re.sub("[أإآ]", "ا", kept)).split())


def _pick_point(outcome: RoleOutcome) -> tuple[Pick, tuple[float, float] | None]:
    if outcome.result is None:
        code = outcome.error.code if outcome.error else "bad_response"
        return Pick(role=outcome.role, error=code), None
    res = outcome.result
    meta: dict[str, Any] = {
        "role": outcome.role,
        "model": res.model,
        "latency_ms": res.latency_ms,
        "input_tokens": res.usage.input_tokens,
        "output_tokens": res.usage.output_tokens,
        "cache_read_tokens": res.usage.cache_read_tokens,
        "cache_write_tokens": res.usage.cache_write_tokens,
    }
    try:
        frac = parse_point(res.text)
    except BadReplyError:
        return Pick(error="bad_reply", **meta), None
    return Pick(**meta), frac


async def decide(brain: Asker, req: PointRequest, ahead: SizeAhead | None = None) -> Decision:
    """Decide where to point for one question. Never raises for model trouble:
    every failure becomes a decision that does not point."""
    language = req.language or detect_language(req.question)
    return await _Run(brain, req, language, ahead).run()


__all__ = ["Asker", "Rect", "SizeAhead", "decide"]
