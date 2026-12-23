"""Guide bench: step-by-step tasks asked one step at a time on captured screens.

Tasks live in ``pointing/guide/tasks.toml``. Each names a goal in both languages and the
controls that lead to it, one screen per step, then the screen that shows it is finished.
Every step is asked as the product asks it: the goal, that step's screen, and the names
of the controls pressed so far (the right ones, so one mistake is counted once). The
last question of a task must be answered "done" by both models. Where the last screen is
an index, ``end_also`` lists controls that are as fair an answer as "done". Where it is a
form, "You're there" must name one of its fields, listed in ``end_fields``.

- right: pointed at the step's control, or said done on the last screen.
- wrong: pointed at anything else, or said done too early. A false "done" ends a guide
  before the task is finished, so it counts like a wrong point.
- refused: anything else. The product then says it isn't sure and does not point.

A task is finished when every one of its questions is right. Without ``--live`` nothing
is asked: the command checks the tasks and shows which screens still need capturing.
"""

from __future__ import annotations

import asyncio
import datetime as dt
import json
import tomllib
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any, Literal

from isensei_sidecar.brain.adapter import RoleOutcome
from isensei_sidecar.brain.types import ChatResult, Usage
from isensei_sidecar.point import Decision, PointRequest, StepAhead, decide
from isensei_sidecar.point.decide import FIELD_TYPES
from isensei_sidecar.point.step_ahead import only_typed, same_controls
from isensei_sidecar.point.types import Candidate, Target

from isensei_bench.docs import Meter
from isensei_bench.load import DATA_DIR, DataError, TestSet
from isensei_bench.match import candidate_at, resolve, screen_digest, target_matches
from isensei_bench.model import LANGS, Case, Item, Lang, Screen
from isensei_bench.pointers.wp4 import snapshot_json
from isensei_bench.run import git_commit
from isensei_bench.score import PASS_RIGHT, PASS_WRONG, wilson

TASKS = DATA_DIR / "guide" / "tasks.toml"
SCHEMA = "isensei.bench.guide.results/1"
PASS_FINISHED = 0.70
CAP_DOLLARS = 20.0
# Per question language, of about 226 questions: 5 wrong is past the 2% bar.
MAX_WRONG = 5
# Rough price of a question on a screen the models have not seen, before any has run.
FIRST_CENTS = 6.0

Verdict = Literal["right", "wrong", "refused", "error"]


@dataclass(frozen=True)
class Step:
    state: str
    target: str
    typed: bool = False  # the person types in it as well
    also: tuple[str, ...] = ()  # other controls that are as fair a next step


@dataclass(frozen=True)
class Task:
    id: str
    app: str
    goal: dict[Lang, str]
    ui: tuple[Lang, ...]  # screens to ask it on
    steps: tuple[Step, ...]
    end: str  # state that shows the task is finished
    end_also: tuple[str, ...] = ()  # controls that are as fair there as "done"
    # end_also was added after answers had been seen: the main score leaves it out, and
    # the report shows what it would change.
    end_reviewed: bool = False
    end_fields: tuple[str, ...] = ()  # fields of the form at the end, for "You're there"

    @property
    def states(self) -> tuple[str, ...]:
        return (*(s.state for s in self.steps), self.end)


@dataclass(frozen=True)
class GuideCase:
    task: Task
    lang: Lang
    ui: Lang
    at: int  # index of the step asked for; len(steps) asks whether it is finished

    @property
    def id(self) -> str:
        return f"{self.task.id}.{self.lang}@{self.ui}#{self.at + 1}"

    @property
    def run_id(self) -> str:
        """One whole guide: a task in one language on one kind of screen."""
        return self.id.rpartition("#")[0]

    @property
    def last(self) -> bool:
        return self.at == len(self.task.steps)


def load_tasks(path: Path | None = None) -> list[Task]:
    path = path or TASKS
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    out: list[Task] = []
    for i, raw in enumerate(data.get("task") or [], 1):
        where = f"{path.name}: task {raw.get('id') or i}"
        try:
            task = Task(
                id=raw["id"],
                app=raw["app"],
                goal={lang: raw["goal"][lang] for lang in LANGS},
                ui=tuple(raw["ui"]),
                steps=tuple(
                    Step(
                        s["state"],
                        s["target"],
                        bool(s.get("typed", False)),
                        tuple(s.get("also", ())),
                    )
                    for s in raw["steps"]
                ),
                end=raw["end"],
                end_also=tuple(raw.get("end_also", ())),
                end_reviewed=bool(raw.get("end_reviewed", False)),
                end_fields=tuple(raw.get("end_fields", ())),
            )
        except (KeyError, TypeError) as exc:
            raise DataError(f"{where}: missing or bad field {exc}") from None
        if not task.steps or not task.ui or any(u not in LANGS for u in task.ui):
            raise DataError(f"{where}: needs steps, and ui en or ar")
        out.append(task)
    return out


def check(ts: TestSet, tasks: Iterable[Task]) -> list[str]:
    """What is wrong with the tasks. Screens not captured yet are no problem."""
    problems: list[str] = []
    seen: set[str] = set()
    for t in tasks:
        if t.id in seen:
            problems.append(f"{t.id}: used twice")
        seen.add(t.id)
        problems += [
            f"{t.id}: unknown state {t.app}/{s}" for s in t.states if (t.app, s) not in ts.states
        ]
        # The models are told what was pressed, so the next screen must be what that opens.
        for n, (step, state) in enumerate(zip(t.steps, t.states[1:], strict=True), 1):
            known = ts.states.get((t.app, state))
            if known and known.opened_by and step.target not in known.opened_by:
                problems.append(f"{t.id}: step {n}: {step.target} doesn't open {t.app}/{state}")
        presses = [(f"step {n}", s.state, (s.target, *s.also)) for n, s in enumerate(t.steps, 1)]
        for at, state, fair in (*presses, ("end", t.end, (*t.end_also, *t.end_fields))):
            for tid in fair:
                target = ts.targets.get((t.app, tid))
                if target is None:
                    problems.append(f"{t.id}: {at}: unknown target {tid}")
                    continue
                for ui in t.ui:
                    if not target.automation_id and not target.names.get(ui):
                        problems.append(f"{t.id}: {at}: {tid} has no {ui} name")
                    screen = ts.screens.get((t.app, state, ui))
                    if screen is not None and not resolve(target, screen):
                        problems.append(f"{t.id}: {at}: {tid} is not on {screen.key}")
    return problems


def missing(ts: TestSet, tasks: Iterable[Task]) -> list[str]:
    """Screens the tasks need that are not captured yet."""
    need = {(t.app, s, ui) for t in tasks for ui in t.ui for s in t.states}
    return sorted(f"{a}/{s}.{ui}" for a, s, ui in need if (a, s, ui) not in ts.screens)


def cases_of(ts: TestSet, tasks: Iterable[Task], langs: Iterable[Lang] = LANGS) -> list[GuideCase]:
    """Every question of the guides whose screens are all there, one guide after another."""
    langs = tuple(langs)
    return [
        GuideCase(t, lang, ui, at)
        for t in tasks
        for ui in t.ui
        if all((t.app, s, ui) in ts.screens for s in t.states)
        for lang in langs
        for at in range(len(t.steps) + 1)
    ]


def screen_of(ts: TestSet, case: GuideCase) -> Screen:
    return ts.screens[(case.task.app, case.task.states[case.at], case.ui)]


def request_json(ts: TestSet, case: GuideCase) -> dict[str, Any]:
    """What the app sends for this step."""
    task, screen = case.task, screen_of(ts, case)
    item = Item(case.id, task.app, screen.state, case.lang, task.goal[case.lang], (), "task", ())
    obj = {
        "question": item.question,
        "language": item.lang,
        "snapshot": snapshot_json(Case(item, screen)),
    }
    done = []
    for step in task.steps[: case.at]:
        on = ts.screens[(task.app, step.state, case.ui)]
        pressed = on.candidate(resolve(ts.target(task.app, step.target), on)[0]) or {}
        done.append(
            {
                "name": pressed.get("name", ""),
                "control_type": pressed.get("control_type", ""),
                "typed": step.typed,
            }
        )
    if done:
        obj["guide"] = {"steps": done}
    return obj


def picked(screen: Screen, decision: dict[str, Any]) -> dict[str, Any] | None:
    """The control a decision points at."""
    target = decision.get("target") or {}
    if target.get("id"):
        return screen.candidate(int(target["id"]))
    r = target.get("rect")
    if not r:
        return None
    return candidate_at(screen, (r["left"] + r["right"]) / 2, (r["top"] + r["bottom"]) / 2)


def score(
    ts: TestSet, case: GuideCase, decision: dict[str, Any], reviewed: bool = False
) -> tuple[Verdict, str]:
    """``reviewed`` also accepts the controls a later review found fair on a last screen."""
    action = decision.get("action")
    if action == "error":
        return "error", str(decision.get("reason", ""))
    if decision.get("done"):
        if not case.last:
            return "wrong", "said done too early"
        if decision.get("reason") != "arrived":
            return "right", "done"
        at = picked(screen_of(ts, case), decision)
        name = f"{at.get('control_type')} {at.get('name')!r}" if at else "nothing"
        fields = [ts.target(case.task.app, t) for t in case.task.end_fields]
        if at and any(target_matches(t, at, case.ui, screen_of(ts, case)) for t in fields):
            return "right", f"there, at {name}"
        return "wrong", f"said there, at {name}"
    if action != "point":
        return "refused", str(decision.get("reason", ""))
    screen = screen_of(ts, case)
    at = picked(screen, decision)
    name = f"{at.get('control_type')} {at.get('name')!r}" if at else "nothing"
    if case.last:
        ids = case.task.end_also if reviewed or not case.task.end_reviewed else ()
        late = " when it was finished"
    else:
        step = case.task.steps[case.at]
        ids, late = (step.target, *step.also), ""
    fair = [ts.target(case.task.app, t) for t in ids]
    if at is not None and any(target_matches(t, at, case.ui, screen) for t in fair):
        return "right", name
    return "wrong", f"pointed at {name}{late}"


@dataclass
class Outcome:
    case: GuideCase
    verdict: Verdict
    why: str
    decision: dict[str, Any]
    digest: str
    dollars: float = 0.0
    reviewed: Verdict | None = None  # when the review of the last screens changes it

    def to_json(self) -> dict[str, Any]:
        return {
            "type": "case",
            "id": self.case.id,
            "question": self.case.task.goal[self.case.lang],
            "screen_digest": self.digest,
            "verdict": self.verdict,
            "why": self.why,
            "dollars": round(self.dollars, 5),
            "decision": self.decision,
        }


def _request(ts: TestSet, case: GuideCase, image: bool) -> PointRequest:
    obj = request_json(ts, case) | {"guiding": True}
    if not image:  # decoding it is slow
        obj["snapshot"].pop("image", None)
    return PointRequest.from_json(obj)


def _typing(
    ts: TestSet, case: GuideCase, image: bool = True
) -> tuple[PointRequest, Candidate] | None:
    """The question before this one and the field it leads to, when that step was typing."""
    if case.at == 0 or not case.task.steps[case.at - 1].typed:
        return None
    then = replace(case, at=case.at - 1)
    before = _request(ts, then, image)
    target = ts.target(case.task.app, case.task.steps[then.at].target)
    field = resolve(target, screen_of(ts, then))[0]
    return before, next(c for c in before.snapshot.candidates if c.id == field)


def typed_only(ts: TestSet, cases: Iterable[GuideCase]) -> list[GuideCase]:
    """The steps that follow typing which changed nothing else on the screen: there the
    product can use the answer it asked for while the person typed."""
    known: dict[tuple[str, Lang, int], bool] = {}

    def fits(case: GuideCase) -> bool:
        # The list first: the pictures take long to decode.
        for image, same in ((False, same_controls), (True, only_typed)):
            was = _typing(ts, case, image)
            if was is None:
                return False
            if not same(was[0].snapshot, _request(ts, case, image).snapshot, was[1]):
                return False
        return True

    out = []
    for c in cases:
        key = (c.task.id, c.ui, c.at)  # the question's language changes no screen
        if key not in known:
            known[key] = fits(c)
        if known[key]:
            out.append(c)
    return out


async def _ask_ahead(meter: Meter, ts: TestSet, case: GuideCase) -> dict[str, Any]:
    """Asks for this step on the screen before the typing, as the product does."""
    was = _typing(ts, case)
    assert was is not None  # noqa: S101 - see typed_only
    before, c = was
    at = Target(c.id, c.name, c.control_type, c.rect, c.enabled)
    ahead = StepAhead()
    ahead.start(meter, before, Decision("point", case.lang, "agreed", target=at))
    found = await ahead.take(_request(ts, case, image=True), wait=120)
    return found.to_json() if found else {"action": "not_sure", "reason": "asks_again"}


async def ask(meter: Meter, ts: TestSet, case: GuideCase, ahead: bool = False) -> Outcome:
    before = meter.spent
    try:
        if ahead:
            decision = await _ask_ahead(meter, ts, case)
        else:
            d = await decide(meter, PointRequest.from_json(request_json(ts, case)))
            decision = d.to_json()
    except Exception as exc:  # noqa: BLE001 - one broken case must not lose the run
        decision = {"action": "error", "reason": f"crashed: {type(exc).__name__}"}
    verdict, why = score(ts, case, decision)
    digest = screen_digest(screen_of(ts, case))
    after = _reviewed(ts, case, decision)
    return Outcome(case, verdict, why, decision, digest, meter.spent - before, after)


def at_new_field(ts: TestSet, case: GuideCase, decision: dict[str, Any]) -> bool:
    """Whether a saved step pointed at a field not typed in yet, where the product now asks
    one more question: was getting here all the person wanted?"""
    if case.at == 0 or decision.get("action") != "point":
        return False
    c = picked(screen_of(ts, case), decision)
    if c is None or c.get("control_type") not in FIELD_TYPES:
        return False
    done = request_json(ts, case)["guide"]["steps"]
    typed_in = {(s["control_type"], s["name"]) for s in done if s["typed"]}
    return (c["control_type"], c["name"]) not in typed_in


class SavedRounds:
    """Plays back every reply of a saved run in order, so that a question the product asks
    after them can be tested without paying for them again."""

    def __init__(self, brain: Any, decisions: Mapping[str, dict[str, Any]]) -> None:
        self.brain, self.decisions = brain, decisions
        self.left: list[dict[str, Any]] = []

    @property
    def config(self) -> Any:
        return self.brain.config

    def begin(self, case_id: str) -> None:
        self.left = list(self.decisions.get(case_id, {}).get("rounds") or ())

    async def ask_roles(self, roles: Sequence[str], request: Any) -> list[Any]:
        if not self.left:
            return list(await self.brain.ask_roles(roles, request))
        picks = {p["role"]: p for p in self.left.pop(0)["picks"]}
        if set(picks) != set(roles) or any(p["error"] for p in picks.values()):
            raise DataError("the saved run went another way")
        return [_saved_reply(picks[r]) for r in roles]


def _saved_reply(pick: dict[str, Any]) -> RoleOutcome:
    reply = ChatResult(
        text=json.dumps({"answer": "", **pick}),
        provider="saved",
        model=pick["model"],
        usage=Usage(input_tokens=0, output_tokens=0),
        latency_ms=pick["latency_ms"],
    )
    return RoleOutcome(pick["role"], result=reply)


class SavedPicker:
    """Plays back the picker's first reply of a saved run, so that a change to the checker
    alone can be tested without paying for the picker again. Later rounds are asked live."""

    def __init__(self, brain: Any, decisions: Mapping[str, dict[str, Any]]) -> None:
        self.brain, self.decisions = brain, decisions
        self.saved: dict[str, Any] | None = None

    @property
    def config(self) -> Any:
        return self.brain.config

    def begin(self, case_id: str) -> None:
        """The next call is the first of this question."""
        rounds = self.decisions.get(case_id, {}).get("rounds") or [{}]
        self.saved = next(
            (p for p in rounds[0].get("picks", ()) if p["role"] == "picker" and not p["error"]),
            None,
        )

    async def ask_roles(self, roles: Sequence[str], request: Any) -> list[Any]:
        pick, self.saved = self.saved, None
        if pick is None or "picker" not in roles:
            return list(await self.brain.ask_roles(roles, request))
        live = await self.brain.ask_roles([r for r in roles if r != "picker"], request)
        by_role = {o.role: o for o in live} | {"picker": _saved_reply(pick)}
        return [by_role[r] for r in roles]


@dataclass
class Run:
    outcomes: list[Outcome]
    spent: float = 0.0
    stopped: str = ""


def run_live(
    brain: Any,
    ts: TestSet,
    cases: list[GuideCase],
    cap: float = CAP_DOLLARS,
    max_wrong: int = MAX_WRONG,
    sink: Callable[[Outcome], None] | None = None,
    ahead: bool = False,
) -> Run:
    """Asks every case in turn, handing each result to ``sink`` at once. Stops before
    the spend could pass ``cap``, and once ``max_wrong`` answers in one language are
    wrong."""
    meter, run = Meter(brain), Run([])

    async def go() -> None:
        dearest, wrong = FIRST_CENTS / 100, dict.fromkeys(LANGS, 0)
        for case in cases:
            if meter.spent + dearest > cap:
                run.stopped = f"dollar cap: ${meter.spent:.2f} spent of ${cap:.2f}"
                return
            if isinstance(brain, SavedPicker | SavedRounds):
                brain.begin(case.id)
            o = await ask(meter, ts, case, ahead)
            run.outcomes.append(o)
            if sink:
                sink(o)
            dearest = max(dearest, o.dollars)
            wrong[case.lang] += o.verdict == "wrong"
            if wrong[case.lang] >= max_wrong:
                run.stopped = f"{max_wrong} wrong answers in {case.lang}"
                return

    try:
        asyncio.run(go())
    except KeyboardInterrupt:
        run.stopped = "interrupted"
    run.spent = meter.spent
    return run


def header(label: str, roles: dict[str, str], cap: float, max_wrong: int) -> dict[str, Any]:
    return {
        "type": "run",
        "schema": SCHEMA,
        "label": label,
        "started": dt.datetime.now(dt.UTC).isoformat(timespec="seconds"),
        "commit": git_commit(),
        "roles": roles,
        "stops": {"dollars": cap, "wrong": max_wrong},
    }


def read_results(
    path: Path, ts: TestSet, tasks: Iterable[Task]
) -> tuple[dict[str, Any], list[Outcome]]:
    """A saved run, scored again with the tasks and targets as they are now. Answers to a
    question or a screen that has changed since are left out."""
    now = {c.id: c for c in cases_of(ts, tasks)}
    head: dict[str, Any] = {}
    out: list[Outcome] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        try:
            obj = json.loads(line)
        except json.JSONDecodeError:
            break  # cut off by a crash
        if obj.get("type") == "run":
            head = obj
            continue
        case = now.get(obj.get("id", ""))
        if case is None or obj["question"] != case.task.goal[case.lang]:
            continue
        digest = screen_digest(screen_of(ts, case))
        if digest != obj["screen_digest"]:
            continue
        verdict, why = score(ts, case, obj["decision"])
        after = _reviewed(ts, case, obj["decision"])
        out.append(Outcome(case, verdict, why, obj["decision"], digest, obj["dollars"], after))
    if head.get("schema") != SCHEMA:
        raise DataError(f"{path}: not a guide bench results file")
    return head, out


def latest(outcomes: Iterable[Outcome]) -> list[Outcome]:
    """One answer per question when several runs asked it: the last file's."""
    return list({o.case.id: o for o in outcomes}.values())


def _reviewed(ts: TestSet, case: GuideCase, decision: dict[str, Any]) -> Verdict | None:
    after = score(ts, case, decision, reviewed=True)[0]
    return after if after != score(ts, case, decision)[0] else None


def _share(k: int, n: int) -> str:
    return f"{k}/{n} ({100 * k / n:.1f}%)" if n else "-"


def report(
    outcomes: list[Outcome],
    heads: list[dict[str, Any]],
    planned: list[GuideCase],
    stopped: str = "",
) -> str:
    """``planned`` is every question of the whole test: with fewer answers than that,
    nothing passes yet."""
    lines = [
        "| Language | Screens | Questions | Right | Wrong | Refused | Tasks finished | Passes |",
        "|---|---|---:|---:|---:|---:|---:|---|",
    ]
    for lang in LANGS:
        for name, web in (("Chrome", True), ("all", None)):
            rows = [
                o
                for o in outcomes
                if o.case.lang == lang and (web is None or o.case.task.app == "chrome")
            ]
            if not rows:
                continue
            n = len(rows)
            plan = {
                c.id for c in planned if c.lang == lang and (web is None or c.task.app == "chrome")
            }
            left = len(plan - {o.case.id for o in rows})
            right = sum(o.verdict == "right" for o in rows)
            wrong = sum(o.verdict == "wrong" for o in rows)
            runs: dict[str, list[Outcome]] = {}
            for o in rows:
                runs.setdefault(o.case.run_id, []).append(o)
            whole = [r for r in runs.values() if len(r) == len(r[0].case.task.steps) + 1]
            finished = sum(all(o.verdict == "right" for o in r) for r in whole)
            passes = (
                right / n >= PASS_RIGHT
                and wrong / n < PASS_WRONG
                and bool(whole)
                and finished / len(whole) >= PASS_FINISHED
            )
            lines.append(
                f"| {lang} | {name} | {n} | {_share(right, n)} | {_share(wrong, n)} "
                f"| {n - right - wrong} | {_share(finished, len(whole))} "
                f"| {f'not finished, {left} left' if left else 'yes' if passes else 'no'} |"
            )
    for lang in LANGS:
        rows = [o for o in outcomes if o.case.lang == lang]
        if rows:
            _, high = wilson(sum(o.verdict == "wrong" for o in rows), len(rows))
            lines.append(f"\n{lang}: with 95% certainty, wrong is under {100 * high:.1f}%.")
    for lang in LANGS:
        ends = [o for o in outcomes if o.case.lang == lang and o.case.last]
        if ends:
            right, wrong = (sum(o.verdict == v for o in ends) for v in ("right", "wrong"))
            lines.append(
                f"\n{lang}, last screens alone: {right} right, {wrong} wrong of {len(ends)}."
            )
    if any(o.reviewed for o in outcomes):
        names = sorted({o.case.task.id for o in outcomes if o.reviewed})
        lines.append(
            "\nA review after these answers were seen found that pointing on the last screen is "
            f"as fair as done in {', '.join(names)}. Not counted above. If it were:"
        )
        for lang in LANGS:
            for name, web in (("Chrome", True), ("all", None)):
                marks = [
                    o.reviewed or o.verdict
                    for o in outcomes
                    if o.case.lang == lang and (web is None or o.case.task.app == "chrome")
                ]
                if marks:
                    n = len(marks)
                    lines.append(
                        f"- {lang}, {name}: {_share(marks.count('right'), n)} right, "
                        f"{_share(marks.count('wrong'), n)} wrong"
                    )
    lines.append(f"\nThese answers cost about ${sum(o.dollars for o in outcomes):.2f}.")
    asked = [r for o in outcomes for r in o.decision.get("rounds", ()) if r["kind"] == "arrival"]
    if asked:
        slow = sum(any(p["error"] == "timeout" for p in r["picks"]) for r in asked)
        lines.append(
            f"\nAsked whether the person was there: {len(asked)}, no reply in time: {slow}."
        )
    if stopped:
        lines.append(f"\nStopped early: {stopped}.")
    for title, verdicts in (("Wrong", ("wrong",)), ("Refused or failed", ("refused", "error"))):
        bad = [o for o in outcomes if o.verdict in verdicts]
        if bad:
            lines += [f"\n{title}:\n", *(f"- {o.case.id}: {o.why}" for o in bad)]
    lines.append("\nRuns:\n")
    lines += [f"- {h['label']}: {h['started']}, commit {h['commit']}, {h['roles']}" for h in heads]
    return "\n".join(lines)
