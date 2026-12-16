"""Lesson bench: recorded lessons asked on every captured screen, scored for wrong points.

Cases live in ``pointing/lessons/cases.toml``; lessons in ``pointing/lessons/<app>/<id>/``.

- Free, no models: which step the local step finder proposes to the models (the first
  half of the product path), and what the exact-match shortcut (``lesson_exact``, off in
  the product) would point at.
- ``live``: the product path, ``Lessons.answer`` with both models. Costs money; the
  command states an estimate first.
"""

from __future__ import annotations

import asyncio
import base64
import tomllib
from collections import Counter
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Literal

from isensei_sidecar.lessons import Lesson, LessonError, Lessons, Library, load_lesson
from isensei_sidecar.lessons.library import same_app
from isensei_sidecar.lessons.match import TargetMatch, current_step
from isensei_sidecar.point import PointRequest
from isensei_sidecar.point.types import Candidate

from isensei_bench.load import DATA_DIR, DataError, TestSet
from isensei_bench.model import Screen

LESSONS_DIR = DATA_DIR / "lessons"
KINDS = (
    "right_state",
    "other_language",
    "after_pointing",
    "wrong_state",
    "wrong_app",
    "stale",
)
# Paid live runs go in two stages: the risky cases first (stop if more than one is
# wrong), then the normal ones. wrong_app cases never reach the models.
STAGES = {
    "risky": ("wrong_state", "stale", "other_language", "after_pointing"),
    "normal": ("right_state",),
}
# Processes that run several apps; there the module is the bench app id (calc, writer).
SHARED_PROCESSES = {"soffice.bin"}
# Rough ceiling per live case: two short lesson picks plus one pointing round on a new
# screen (cache cold). Repeats on the same screen cost less.
LIVE_CENTS_PER_CASE = 4.0

Verdict = Literal["right", "wrong", "refused"]


@dataclass(frozen=True)
class LessonCase:
    lesson: str
    screen: str  # "<app>/<state>.<ui>"
    lang: str  # the question's language
    expect: int | None  # mark id, or None for "no point"
    kind: str
    step: int = 0  # the lesson step ``expect`` belongs to (1-based), 0 for no point
    after: int | None = None  # iSensei just pointed at this step (1-based)

    @property
    def id(self) -> str:
        tail = f"+after{self.after}" if self.after else ""
        return f"{self.lesson}@{self.screen}:{self.lang}{tail}"


def load_cases(path: Path | None = None) -> list[LessonCase]:
    path = path or LESSONS_DIR / "cases.toml"
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    out: list[LessonCase] = []
    for i, raw in enumerate(data.get("case") or [], 1):
        expect = raw.get("expect")
        kind = raw.get("kind")
        after = raw.get("after")
        if expect != "none" and not (isinstance(expect, int) and expect > 0):
            raise DataError(f'{path}: case {i}: expect must be a mark id or "none"')
        if kind not in KINDS:
            raise DataError(f"{path}: case {i}: kind must be one of {KINDS}")
        if raw.get("lang") not in ("en", "ar"):
            raise DataError(f"{path}: case {i}: lang must be en or ar")
        out.append(
            LessonCase(
                lesson=str(raw["lesson"]),
                screen=str(raw["screen"]),
                lang=str(raw["lang"]),
                expect=None if expect == "none" else expect,
                kind=kind,
                step=int(raw.get("step") or 0),
                after=after if isinstance(after, int) else None,
            )
        )
    return out


def load_lessons(root: Path | None = None) -> dict[str, Lesson]:
    root = root or LESSONS_DIR
    return {x.id: x for x in (load_lesson(p.parent) for p in sorted(root.glob("*/*/lesson.toml")))}


def screen_of(ts: TestSet, case: LessonCase) -> Screen:
    app, rest = case.screen.split("/", 1)
    state, ui = rest.rsplit(".", 1)
    screen = ts.screens.get((app, state, ui))
    if screen is None:
        raise DataError(f"{case.id}: screen not captured")
    return screen


def process_of(screen: Screen) -> str:
    window = screen.dump.get("window") or {}
    return str(screen.meta.get("process") or window.get("process_name") or "")


def module_of(screen: Screen) -> str:
    """What the core sends as ``window.module``: which app of a shared process."""
    return screen.app if process_of(screen).casefold() in SHARED_PROCESSES else ""


def app_name(ts: TestSet, screen: Screen) -> str:
    """What the core sends as ``window.app``: the product name for a shared process,
    else the program name without its extension."""
    if module_of(screen):
        return ts.apps.get(screen.app, "")
    return process_of(screen).rsplit(".", 1)[0]


def reaches_lesson(lesson: Lesson, screen: Screen) -> bool:
    """The lesson is offered at all on this screen (same app)."""
    return process_of(screen).casefold() == lesson.process.casefold() and same_app(
        lesson, module_of(screen)
    )


def score(expect: int | None, pointed: int | None) -> Verdict:
    if pointed is None:
        return "right" if expect is None else "refused"
    return "right" if pointed == expect else "wrong"


@dataclass
class Tally:
    n: int = 0
    counts: Counter[str] = field(default_factory=Counter)

    def add(self, verdict: Verdict) -> None:
        self.n += 1
        self.counts[verdict] += 1

    def rate(self, verdict: Verdict) -> float:
        return self.counts[verdict] / self.n if self.n else 0.0


@dataclass(frozen=True)
class Outcome:
    case: LessonCase
    pointed: int | None
    step: int | None  # 1-based step used, if a lesson answered
    note: str = ""

    @property
    def verdict(self) -> Verdict:
        return score(self.case.expect, self.pointed)


def _proposal(
    lesson: Lesson, screen: Screen, case: LessonCase
) -> tuple[int, dict[int, TargetMatch]]:
    cands = tuple(Candidate.from_json(c) for c in screen.candidates)
    return current_step(lesson, cands, case.after - 1 if case.after else None)


def local_outcome(ts: TestSet, lessons: dict[str, Lesson], case: LessonCase) -> Outcome:
    """What the exact-match shortcut would do, with no models. A lesson for another app
    is never used; a step without one exact match would go to the models (no point here)."""
    lesson = lessons[case.lesson]
    screen = screen_of(ts, case)
    if not reaches_lesson(lesson, screen):
        return Outcome(case, None, None, "other app")
    idx, found = _proposal(lesson, screen, case)
    m = found.get(idx)
    if m is not None and m.found == "exact" and m.candidate is not None:
        return Outcome(case, m.candidate.id, idx + 1, "exact")
    return Outcome(case, None, idx + 1, m.found if m else "no control")


def tally(outcomes: list[Outcome]) -> dict[str, Tally]:
    out: dict[str, Tally] = {}
    for o in outcomes:
        for key in ("all", o.case.kind, f"lang:{o.case.lang}"):
            out.setdefault(key, Tally()).add(o.verdict)
        if o.case.expect is not None:
            out.setdefault(f"point:{o.case.lang}", Tally()).add(o.verdict)
    return out


def report(title: str, outcomes: list[Outcome]) -> str:
    t = tally(outcomes)
    lines = [
        f"## {title}",
        "",
        "| cases | n | right | wrong | no point (refused) |",
        "|---|---|---|---|---|",
    ]
    for key in ("all", *KINDS):
        if key in t:
            x = t[key]
            lines.append(
                f"| {key} | {x.n} | {x.counts['right']} | {x.counts['wrong']} "
                f"| {x.counts['refused']} |"
            )
    lines += [
        "",
        "| question language | cases | right | wrong | pointed right, of cases that should point |",
        "|---|---|---|---|---|",
    ]
    for lang in ("en", "ar"):
        if f"lang:{lang}" in t:
            x, p = t[f"lang:{lang}"], t.get(f"point:{lang}", Tally())
            lines.append(
                f"| {lang} | {x.n} | {x.rate('right'):.1%} | {x.rate('wrong'):.1%} "
                f"| {p.counts['right']} of {p.n} = {p.rate('right'):.1%} |"
            )
    a = t.get("all", Tally())
    bar = "pass" if a.rate("wrong") < 0.02 else "FAIL"
    lines += [
        "",
        f"Wrong points: {a.counts['wrong']} of {a.n} = {a.rate('wrong'):.1%} (under 2%: {bar}).",
    ]
    wrong = [o for o in outcomes if o.verdict == "wrong"]
    if wrong:
        lines += ["", "Wrong points:"]
        lines += [
            f"- {o.case.id}: pointed at {o.pointed}, expected {o.case.expect or 'no point'} "
            f"(step {o.step}, {o.note})"
            for o in wrong
        ]
    return "\n".join(lines)


def proposals(ts: TestSet, lessons: dict[str, Lesson], cases: list[LessonCase]) -> str:
    """Free check of the product path's first half: for each case that should point,
    does the local step finder propose the right step to the models? A wrong proposal
    can't cause a wrong point by itself (the models must agree on that step's control
    and judge that it fits), but it turns a right answer into a refusal."""
    good: Counter[str] = Counter()
    total: Counter[str] = Counter()
    misses: list[str] = []
    for c in cases:
        if c.expect is None:
            continue
        idx, _ = _proposal(lessons[c.lesson], screen_of(ts, c), c)
        total[c.lang] += 1
        if idx + 1 == c.step:
            good[c.lang] += 1
        else:
            misses.append(f"- {c.id} ({c.kind}): proposed step {idx + 1}, expected {c.step}")
    lines = ["## Step proposed to the models (product path, first half, no models)", ""]
    for lang in sorted(total):
        rate = good[lang] / total[lang]
        lines.append(f"- {lang}: right step {good[lang]} of {total[lang]} = {rate:.1%}")
    if misses:
        lines += ["", "Wrong step proposed:", *misses]
    return "\n".join(lines)


def live_cost(
    ts: TestSet, lessons: dict[str, Lesson], cases: list[LessonCase]
) -> tuple[int, float]:
    """Cases that reach the models (another app's lessons never do) and a cost ceiling
    in dollars."""
    n = sum(1 for c in cases if reaches_lesson(lessons[c.lesson], screen_of(ts, c)))
    return n, n * LIVE_CENTS_PER_CASE / 100


# ----------------------------------------------------------------- live


def _library_for(lessons: dict[str, Lesson], case: LessonCase) -> list[Lesson]:
    """The case's lesson plus every lesson that teaches something else (variants of the
    same task would make the lesson pick a coin toss)."""
    own = lessons[case.lesson]
    return [own] + [
        x for x in lessons.values() if x.id != own.id and x.title.get("en") != own.title.get("en")
    ]


class _FixedLibrary(Library):
    def __init__(self, items: list[Lesson]) -> None:
        super().__init__([])
        self._items = items

    def scan(self) -> tuple[list[Lesson], list[LessonError]]:
        return list(self._items), []


def question_for(lesson: Lesson, lang: str) -> str:
    qs = lesson.questions.get(lang) or lesson.questions.get("en") or ()
    return qs[0] if qs else lesson.title_in("ar" if lang == "ar" else "en")


def request_for(ts: TestSet, lesson: Lesson, case: LessonCase) -> PointRequest:
    screen = screen_of(ts, case)
    window = screen.dump.get("window") or {}
    snap: dict[str, Any] = {
        "status": screen.dump.get("status", "ok"),
        "window": {
            "rect": window.get("rect"),
            "rtl_layout": bool(window.get("rtl_layout")),
            "process": process_of(screen),
            "app": app_name(ts, screen),
            "module": module_of(screen),
        },
        "candidates": screen.candidates,
    }
    if screen.image_png:
        snap["image"] = {"png": base64.b64encode(screen.image_png).decode("ascii")}
    return PointRequest.from_json(
        {"question": question_for(lesson, case.lang), "language": case.lang, "snapshot": snap}
    )


async def live_outcome(
    brain: Any, ts: TestSet, lessons: dict[str, Lesson], case: LessonCase
) -> Outcome:
    lesson = lessons[case.lesson]
    answerer = Lessons(_FixedLibrary(_library_for(lessons, case)))
    if case.after:
        answerer.remember(lesson.id, case.after - 1, module_of(screen_of(ts, case)))
    d = await answerer.answer(brain, request_for(ts, lesson, case))
    if d is None:
        return Outcome(case, None, None, "no lesson")
    pointed = d.target.id if d.action == "point" and d.target is not None else None
    step = d.lesson.step if d.lesson is not None else None
    return Outcome(case, pointed, step, f"{d.action}/{d.reason}")


def run_live(
    brain: Any,
    ts: TestSet,
    lessons: dict[str, Lesson],
    cases: list[LessonCase],
    progress: Callable[[int, int], None] | None = None,
    max_wrong: int | None = None,
) -> list[Outcome]:
    """Ask every case in turn. With ``max_wrong``, stop as soon as more points than that
    are wrong, so a bad run costs little."""

    async def go() -> list[Outcome]:
        out: list[Outcome] = []
        wrong = 0
        for i, c in enumerate(cases, 1):
            o = await live_outcome(brain, ts, lessons, c)
            out.append(o)
            if progress:
                progress(i, len(cases))
            wrong += o.verdict == "wrong"
            if max_wrong is not None and wrong > max_wrong:
                break
        return out

    return asyncio.run(go())
