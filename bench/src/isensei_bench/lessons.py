"""Lesson bench: recorded lessons asked on every captured screen, scored for wrong points.

Cases live in ``pointing/lessons/cases.toml``; lessons in ``pointing/lessons/<app>/<id>/``.

- Free, no models: which step the local step finder proposes to the models (the first
  half of the product path), and what the exact-match shortcut (``lesson_exact``, off in
  the product) would point at.
- ``live``: the product path, ``Lessons.answer`` with both models. Costs money; the
  command states an estimate first and stops before a dollar cap. Every case is saved as
  one JSON line as soon as it is answered (what each model picked, the decision and its
  reason, the score, the cost) under a header with the commit and models, so a run can be
  re-scored, gone on from, and reported together with others for free.
"""

from __future__ import annotations

import asyncio
import base64
import datetime as dt
import json
import tomllib
from collections import Counter
from collections.abc import Callable
from dataclasses import dataclass, field, replace
from pathlib import Path
from typing import Any, Literal

from isensei_sidecar.lessons import Lesson, LessonError, Lessons, Library, load_lesson
from isensei_sidecar.lessons.library import same_app
from isensei_sidecar.lessons.match import TargetMatch, current_step, needs_step_question
from isensei_sidecar.point import PointRequest
from isensei_sidecar.point.types import Candidate

from isensei_bench.docs import ONE_AT_A_TIME, PRICES, Meter
from isensei_bench.load import DATA_DIR, DataError, TestSet
from isensei_bench.model import Screen
from isensei_bench.run import git_commit

LESSONS_DIR = DATA_DIR / "lessons"
# Lessons used with the app in the other language, a set of their own: the lessons above
# are offered to the models together, so adding to them would change every request.
SETS = {"main": LESSONS_DIR, "languages": DATA_DIR / "lesson-languages"}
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
# Rough ceiling per live case: two short text rounds plus one pointing round on a new
# screen (cache cold). Repeats on the same screen cost less.
LIVE_CENTS_PER_CASE = 5.0
CAP_DOLLARS = 12.0
MAX_MISSING = 3  # replies that never came, in a row, before a run stops
SCHEMA = "isensei.bench.lessons.results/1"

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


def other_language(lesson: Lesson, case: LessonCase) -> bool:
    """The app is in another language than the lesson was recorded in."""
    recorded = lesson.ui_language or ("ar" if lesson.id.endswith("-ar") else "en")
    return not case.screen.endswith(f".{recorded}")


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
    note: str = ""  # "<action>/<reason>", or why no lesson applied
    decision: dict[str, Any] | None = None  # live: the product's decision, as JSON
    pick: dict[str, Any] | None = None  # live: the lesson round, when the models were asked
    dollars: float = 0.0  # live: what the replies cost
    replies: tuple[dict[str, Any], ...] = ()  # live: each reply with its token counts

    @property
    def missing(self) -> bool:
        """The picker's or the checker's last reply never came, so this isn't an answer. An
        earlier round that failed and was asked again doesn't count, nor does the optional
        grounder, nor a reply that came but couldn't be read (that is an answer)."""
        if self.note.startswith("crashed"):
            return True
        rounds = [self.pick, *(self.decision or {}).get("rounds", [])]
        asked = [
            [p for p in (r or {}).get("picks", []) if p.get("role") in ("picker", "checker")]
            for r in rounds
        ]
        last: list[Any] = next((picks for picks in reversed(asked) if picks), [])
        return any(p.get("error") and p["error"] != "bad_reply" for p in last)

    @property
    def unreadable(self) -> bool:
        """A reply came but couldn't be read: scored as it falls, and listed."""
        rounds = [self.pick, *(self.decision or {}).get("rounds", [])]
        return any(
            p.get("error") == "bad_reply" for r in rounds for p in (r or {}).get("picks", [])
        )

    @property
    def verdict(self) -> Verdict:
        return score(self.case.expect, self.pointed)

    def to_json(self) -> dict[str, Any]:
        c = self.case
        return {
            "type": "case",
            "id": c.id,
            "lesson": c.lesson,
            "screen": c.screen,
            "lang": c.lang,
            "kind": c.kind,
            "expect": c.expect,
            "expect_step": c.step or None,
            "after": c.after,
            "verdict": self.verdict,
            "pointed": self.pointed,
            "step": self.step,
            "note": self.note,
            "lesson_pick": self.pick,
            "decision": self.decision,
            "dollars": round(self.dollars, 5),
            "replies": list(self.replies),
        }


def outcome_from_json(rec: dict[str, Any], cases: dict[str, LessonCase]) -> Outcome:
    """A saved case, scored again against the current case list."""
    case = cases.get(str(rec.get("id")))
    if case is None:
        raise DataError(f"saved case {rec.get('id')!r} is not in cases.toml")
    return Outcome(
        case,
        rec.get("pointed"),
        rec.get("step"),
        str(rec.get("note") or ""),
        rec.get("decision"),
        rec.get("lesson_pick"),
        float(rec.get("dollars") or 0),
        tuple(rec.get("replies") or ()),
    )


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


def _picks(o: Outcome) -> str:
    """What each model said, in short: the lesson it picked, then each pointing round."""
    out: list[str] = []
    rounds = [o.pick] if o.pick else []
    rounds += [r for r in (o.decision or {}).get("rounds", []) if r.get("kind") != "lesson"]
    for r in rounds:
        said = []
        for p in r.get("picks", []):
            kind = r.get("kind")
            key = kind if kind in ("lesson", "lesson_step") else "box"
            what = p.get("error") or p.get(key)
            said.append(f"{p.get('role')} {what if what is not None else 'none'}")
        out.append(f"{r.get('kind')}: {', '.join(said)}")
    return "; ".join(out)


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
    missing = [o for o in outcomes if o.missing]
    if missing:
        lines += ["", f"Without a reply from both models: {len(missing)}"]
        lines += [f"- {o.case.id}: {o.note} {_picks(o)}".rstrip() for o in missing]
    unreadable = [o for o in outcomes if o.unreadable]
    if unreadable:
        lines += ["", f"With a reply that couldn't be read (scored as it fell): {len(unreadable)}"]
        lines += [f"- {o.case.id}: {o.verdict}, {o.note} {_picks(o)}".rstrip() for o in unreadable]
    spent = sum(o.dollars for o in outcomes)
    if spent:
        lines += ["", f"These answers cost about ${spent:.2f}."]
    a = t.get("all", Tally())
    bar = "pass" if a.rate("wrong") < 0.02 else "FAIL"
    lines += [
        "",
        f"Wrong points: {a.counts['wrong']} of {a.n} = {a.rate('wrong'):.1%} (under 2%: {bar}).",
    ]
    reasons: Counter[tuple[str, str]] = Counter((o.verdict, o.note) for o in outcomes)
    lines += ["", "| result | reason | cases |", "|---|---|---|"]
    lines += [f"| {v} | {n or '-'} | {k} |" for (v, n), k in sorted(reasons.items())]
    wrong = [o for o in outcomes if o.verdict == "wrong"]
    if wrong:
        lines += ["", "Wrong points:"]
        lines += [
            f"- {o.case.id}: pointed at {o.pointed}, expected {o.case.expect or 'no point'} "
            f"(step {o.step}, {o.note}) {_picks(o)}".rstrip()
            for o in wrong
        ]
    refused = [o for o in outcomes if o.verdict == "refused"]
    if refused:
        lines += ["", "Should have pointed, did not:"]
        lines += [
            f"- {o.case.id} ({o.case.kind}): expected {o.case.expect} at step {o.case.step}; "
            f"{o.note or 'no lesson'} {_picks(o)}".rstrip()
            for o in refused
        ]
    return "\n".join(lines)


def proposals(ts: TestSet, lessons: dict[str, Lesson], cases: list[LessonCase]) -> str:
    """Free check of the product path's first half: for each case that should point,
    does the local step finder propose the right step to the models? A wrong proposal
    can't cause a wrong point by itself (the models must agree on that step's control
    and judge that it fits), but it turns a right answer into a refusal. With the app in
    another language than the lesson both models are asked for the step first; those cases
    are counted apart."""
    good: Counter[str] = Counter()
    total: Counter[str] = Counter()
    asked: Counter[str] = Counter()
    misses: list[str] = []
    for c in cases:
        if c.expect is None:
            continue
        lesson, screen = lessons[c.lesson], screen_of(ts, c)
        idx, found = _proposal(lesson, screen, c)
        cands = tuple(Candidate.from_json(x) for x in screen.candidates)
        if needs_step_question(lesson, cands, found):
            asked[c.lang] += 1
            continue
        total[c.lang] += 1
        if idx + 1 == c.step:
            good[c.lang] += 1
        else:
            misses.append(f"- {c.id} ({c.kind}): proposed step {idx + 1}, expected {c.step}")
    lines = ["## Step proposed to the models (product path, first half, no models)", ""]
    for lang in sorted(total):
        rate = good[lang] / total[lang]
        lines.append(f"- {lang}: right step {good[lang]} of {total[lang]} = {rate:.1%}")
    for lang in sorted(asked):
        lines.append(f"- {lang}: {asked[lang]} more where both models are asked for the step")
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
        {
            "question": question_for(lesson, case.lang),
            "language": case.lang,
            "snapshot": snap,
            "settings": ONE_AT_A_TIME,
        }
    )


async def live_outcome(
    brain: Any, ts: TestSet, lessons: dict[str, Lesson], case: LessonCase
) -> Outcome:
    lesson = lessons[case.lesson]
    answerer = Lessons(_FixedLibrary(_library_for(lessons, case)))
    if case.after:
        answerer.remember(lesson.id, case.after - 1, module_of(screen_of(ts, case)))
    a = await answerer.trace(brain, request_for(ts, lesson, case))
    pick = a.pick.to_json() if a.pick is not None else None
    d = a.decision
    if d is None:
        return Outcome(case, None, None, f"no lesson/{a.why}", None, pick)
    pointed = d.target.id if d.action == "point" and d.target is not None else None
    step = d.lesson.step if d.lesson is not None else None
    return Outcome(case, pointed, step, f"{d.action}/{d.reason}", d.to_json(), pick)


def describe_brain(brain: Any) -> dict[str, str]:
    """Models per role, as the pointing bench records them."""
    roles: dict[str, str] = {}
    for name, r in brain.config.roles.items():
        effort = getattr(r, "effort", None)
        roles[name] = f"{getattr(r, 'provider', '?')}:{getattr(r, 'model', '?')}" + (
            f" effort={effort}" if effort else ""
        )
    return roles


def header(
    label: str, roles: dict[str, str], selection: dict[str, Any], cap: float = CAP_DOLLARS
) -> dict[str, Any]:
    return {
        "type": "run",
        "schema": SCHEMA,
        "label": label,
        "started": dt.datetime.now(dt.UTC).isoformat(timespec="seconds"),
        "commit": git_commit(),
        "setup": {"roles": roles, "prices": {m: list(p) for m, p in PRICES.items()}},
        "stops": {"dollars": cap},
        "selection": {k: v for k, v in selection.items() if v},
    }


class ResultsFile:
    """Header first, then each case as soon as it is answered, so a stop or a crash keeps
    every paid case."""

    def __init__(self, path: Path, head: dict[str, Any]) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        self._f = path.open("x", encoding="utf-8", newline="\n")  # never over a paid run
        self._line(head)

    def _line(self, obj: dict[str, Any]) -> None:
        self._f.write(json.dumps(obj, ensure_ascii=False) + "\n")
        self._f.flush()

    def case(self, o: Outcome) -> None:
        self._line(o.to_json())

    def close(self, run: LiveRun) -> None:
        end = {"type": "end", "cases": len(run.outcomes), "dollars": round(run.spent, 4)}
        self._line(end | {"stopped": run.stopped})
        self._f.close()


def write_results(path: Path, head: dict[str, Any], outcomes: list[Outcome]) -> None:
    out = ResultsFile(path, head)
    for o in outcomes:
        out.case(o)
    out.close(LiveRun(outcomes, sum(o.dollars for o in outcomes)))


def read_results(path: Path, cases: list[LessonCase]) -> tuple[dict[str, Any], list[Outcome]]:
    by_id = {c.id: c for c in cases}
    head: dict[str, Any] = {}
    out: list[Outcome] = []
    with path.open(encoding="utf-8") as f:
        for line in f:
            if not line.strip():
                continue
            obj = json.loads(line)
            if obj.get("type") == "run":
                head = obj
            elif obj.get("type") == "case":
                out.append(outcome_from_json(obj, by_id))
    if head.get("schema") != SCHEMA:
        raise DataError(f"{path}: not a lesson bench results file")
    return head, out


def runs_line(heads: list[dict[str, Any]]) -> str:
    """Where the results came from: commit and models of each run."""
    parts = []
    for h in heads:
        roles = ", ".join(f"{k} {v}" for k, v in (h.get("setup") or {}).get("roles", {}).items())
        parts.append(
            f"- {h.get('label', '?')}: started {h.get('started', '?')}, "
            f"commit {h.get('commit') or '?'}, {roles or 'models not recorded'}"
        )
    return "\n".join(parts)


def merged(runs: list[list[Outcome]]) -> list[Outcome]:
    """Each case once: the last file's answer counts, unless only an earlier one has a
    reply from both models."""
    out: dict[str, Outcome] = {}
    for o in (o for run in runs for o in run):
        if not (o.missing and o.case.id in out and not out[o.case.id].missing):
            out[o.case.id] = o
    return list(out.values())


@dataclass
class LiveRun:
    outcomes: list[Outcome]
    spent: float = 0.0
    stopped: str = ""  # why it stopped early, or ""


def run_live(
    brain: Any,
    ts: TestSet,
    lessons: dict[str, Lesson],
    cases: list[LessonCase],
    progress: Callable[[int, int, float], None] | None = None,
    max_wrong: int | None = None,
    cap: float = CAP_DOLLARS,
    sink: Callable[[Outcome], None] | None = None,
) -> LiveRun:
    """Ask every case in turn, handing each answer to ``sink`` as soon as it is there.
    Stops before a case that could take the spend past ``cap``, as soon as more points
    than ``max_wrong`` are wrong, and after three cases in a row without a reply."""
    meter = Meter(brain)
    run = LiveRun([])

    async def go() -> None:
        wrong = missing = 0
        dearest = LIVE_CENTS_PER_CASE / 100
        for i, c in enumerate(cases, 1):
            if meter.spent + dearest > cap:
                run.stopped = f"dollar cap: ${meter.spent:.2f} spent of ${cap:.2f}"
                break
            before = meter.spent
            try:
                o = await live_outcome(meter, ts, lessons, c)
            except Exception as exc:  # noqa: BLE001 - one broken case must not lose the run
                o = Outcome(c, None, None, f"crashed: {type(exc).__name__}")
            o = replace(o, dollars=meter.spent - before, replies=tuple(meter.take()))
            run.outcomes.append(o)
            run.spent = meter.spent
            if sink:
                sink(o)
            if progress:
                progress(i, len(cases), meter.spent)
            dearest = max(dearest, o.dollars)
            wrong += o.verdict == "wrong"
            missing = missing + 1 if o.missing else 0
            if max_wrong is not None and wrong > max_wrong:
                run.stopped = f"{wrong} wrong points"
                break
            if missing >= MAX_MISSING:
                run.stopped = f"{missing} cases in a row without a reply from both models"
                break

    try:
        asyncio.run(go())
    except KeyboardInterrupt:
        run.stopped = "interrupted"
    run.spent = meter.spent
    return run
