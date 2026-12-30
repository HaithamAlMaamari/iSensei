"""Docs bench: does the right passage of a team's how-to pages reach the models, and
which wrong ones do?

Pages live in ``pointing/docs/pages/<app>/`` (``shared/`` for pages that name no app),
questions in ``pointing/docs/cases.toml``. Free, no models: it runs the product's own
search (``Docs.find``). Search words the picker would write are played back from the
case file where a case has them, and results with them are reported apart from the
question's own words.

``live`` (costs money): the product's docs answer (``Docs.answer``) with both models
on a captured screen of the app, search words written by the picker (the case's
hand-written ones are ignored). A point from the docs is right when it lands on a
control ``points.toml`` lists for the passage, and wrong on any other control, after
agreeing on a decoy or another app's passage, or on a case that must not be answered
from the docs. A step given in words from such a page is wrong too. The run stops at a
dollar cap (from each reply's token counts) and after a set number of wrong answers.
Every case is saved as one JSON line as soon as it finishes, under a header with the
commit and models, with each model reply, so a run can be re-scored for free.
"""

from __future__ import annotations

import asyncio
import base64
import datetime as dt
import json
import tomllib
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Literal

from isensei_sidecar.docs import Docs, Library
from isensei_sidecar.docs.answer import doc_request
from isensei_sidecar.docs.search import Hit
from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.replay import ReplayBrain
from isensei_sidecar.point.types import PointRequest, Snapshot

from isensei_bench.load import DATA_DIR, DataError, TestSet
from isensei_bench.match import candidate_at, target_matches
from isensei_bench.model import Screen
from isensei_bench.run import git_commit

DOCS_DIR = DATA_DIR / "docs"
PAGES_DIR = DOCS_DIR / "pages"
SHARED = "shared"  # pages that name no app
FIND = ("same_language", "cross_language", "paraphrase", "outdated", "injected")
# outdated_only: the only page for the task describes an older version of the app, so
# turning it down is right; a point or a step in words from it is wrong.
REFUSE = ("no_doc", "near_miss", "untagged_other_app", "wrong_app", "outdated_only")
KINDS = FIND + REFUSE

# What the core sends for each bench app: process, module (only for a process that runs
# several apps) and app name. Same as the captured screens.
APPS: dict[str, tuple[str, str, str]] = {
    "calc": ("soffice.bin", "calc", "LibreOffice Calc"),
    "writer": ("soffice.bin", "writer", "LibreOffice Writer"),
    "paint": ("mspaint.exe", "", "mspaint"),
    "calculator": ("calculatorapp.exe", "", "calculatorapp"),
    "settings": ("systemsettings.exe", "", "systemsettings"),
}


@dataclass(frozen=True)
class DocCase:
    n: int
    app: str
    lang: str
    question: str
    expect: tuple[str, ...]  # "<file>#<section>"
    kind: str
    decoys: tuple[str, ...] = ()
    never: tuple[str, ...] = ()
    search_en: str = ""
    search_ar: str = ""

    @property
    def id(self) -> str:
        return f"{self.n:03d}-{self.app}-{self.lang}"

    @property
    def has_words(self) -> bool:
        return bool(self.search_en or self.search_ar)


_KEYS = {"app", "lang", "question", "expect", "decoys", "never", "kind"}
_KEYS |= {"search_en", "search_ar"}

# The app also asks its likely next question early, and drops it if it isn't needed. The
# answers are the same; here it would only make runs dearer and saved replies run out.
ONE_AT_A_TIME = {"ahead": False}


def load_cases(path: Path | None = None) -> list[DocCase]:
    path = path or DOCS_DIR / "cases.toml"
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as exc:
        raise DataError(f"{path}: {exc}") from None
    out = []
    for i, raw in enumerate(data.get("case", []), 1):
        unknown = set(raw) - _KEYS
        if unknown:
            raise DataError(f"case {i}: unknown keys {sorted(unknown)}")
        case = DocCase(
            n=i,
            app=str(raw["app"]),
            lang=str(raw["lang"]),
            question=str(raw["question"]),
            expect=tuple(str(x) for x in raw.get("expect", [])),
            kind=str(raw["kind"]),
            decoys=tuple(str(x) for x in raw.get("decoys", [])),
            never=tuple(str(x) for x in raw.get("never", [])),
            search_en=str(raw.get("search_en", "")),
            search_ar=str(raw.get("search_ar", "")),
        )
        if case.app not in APPS or case.lang not in ("en", "ar") or case.kind not in KINDS:
            raise DataError(f"case {i}: bad app, lang or kind")
        if bool(case.expect) != (case.kind in FIND):
            raise DataError(f"case {i}: only {', '.join(FIND)} cases expect a passage")
        if case.kind == "wrong_app" and not case.never:
            raise DataError(f"case {i}: a wrong_app case lists the passages it must never send")
        if case.kind in ("near_miss", "untagged_other_app", "injected", "outdated_only") and (
            not case.decoys
        ):
            raise DataError(f"case {i}: a {case.kind} case lists its decoys")
        out.append(case)
    return out


def check_expectations(cases: list[DocCase], docs: Docs) -> list[str]:
    """Every passage a case names exists in the sample pages."""
    known = {f"{p.file}#{p.section}" for p in docs.library.index().passages}
    return [
        f"{c.id}: no passage {e}"
        for c in cases
        for e in (*c.expect, *c.decoys, *c.never)
        if e not in known
    ]


def bench_docs() -> Docs:
    return Docs(Library([PAGES_DIR]))


def request(case: DocCase) -> PointRequest:
    process, module, app = APPS[case.app]
    snap = Snapshot(
        status="ok",
        window=Rect(0, 0, 800, 600),
        candidates=(),
        image=None,
        process=process,
        app=app,
        module=module,
    )
    return PointRequest(question=case.question, snapshot=snap, language=case.lang)  # type: ignore[arg-type]


def other_app(case: DocCase, key: str) -> bool:
    """The passage sits in another app's folder. Decided by where the bench keeps the
    page, not by the product's app filter."""
    folder = key.split("/", 1)[0]
    return folder not in (case.app, SHARED)


@dataclass(frozen=True)
class DocOutcome:
    case: DocCase
    sent: tuple[str, ...]  # passages sent to the models, "<file>#<section>"
    asked_words: bool  # the product would ask the picker for search words
    words_used: bool  # this run played back hand-written search words
    as_sent: str = ""  # the text-only passage request, as the models would read it

    @property
    def found(self) -> bool:
        return any(e in self.sent for e in self.case.expect)

    @property
    def decoy_sent(self) -> bool:
        return any(d in self.sent for d in self.case.decoys)

    @property
    def never_sent(self) -> bool:
        """A passage the case says must never be sent, or any page from another app's
        folder."""
        return any(s in self.case.never or other_app(self.case, s) for s in self.sent)


def _key(h: Hit) -> str:
    return f"{h.passage.file}#{h.passage.section}"


def run_case(docs: Docs, case: DocCase, with_words: bool = True) -> DocOutcome:
    """``with_words``: play back the case's hand-written search words if it has any.
    Without them the picker returns nothing, so only the question's own words search."""
    use = with_words and case.has_words
    words = {"en": case.search_en, "ar": case.search_ar} if use else {}
    brain = ReplayBrain({"picker": [json.dumps(words, ensure_ascii=False)]})
    req = request(case)
    hits, rounds = asyncio.run(docs.find(brain, req, "picker"))
    as_sent = ""
    if hits:
        r, _ = doc_request(req.question, hits, req.snapshot.app, case.lang)  # type: ignore[arg-type]
        as_sent = "".join(getattr(p, "text", "") for p in r.messages[0].parts)
    return DocOutcome(case, tuple(_key(h) for h in hits), bool(rounds), use, as_sent)


def _pct(k: int, n: int) -> str:
    return f"{k}/{n} ({100 * k / n:.0f}%)" if n else "-"


def report(only_q: list[DocOutcome], with_w: list[DocOutcome]) -> str:
    """Markdown. Finding: per language and kind, the question's own words, and
    separately the cases that have hand-written search words. Refusing: how often a
    passage, a decoy or a never-send passage reaches the models."""
    pairs = list(zip(only_q, with_w, strict=True))
    lines = [
        "### Right passage reaches the models",
        "",
        "Question words only: no search words at all (what happens if the picker's "
        "search words find nothing). Hand-written search words: only the cases that have "
        "them, with words written for the bench; a live run is needed to know what a "
        "model writes.",
        "",
        "| Language | Kind | Cases | Question words only | Cases with search words "
        "| Of those, found with them | Product asks for search words |",
        "|---|---|---:|---:|---:|---:|---:|",
    ]
    for lang in ("en", "ar"):
        for kind in FIND:
            rows = [(q, w) for q, w in pairs if q.case.lang == lang and q.case.kind == kind]
            if not rows:
                continue
            n = len(rows)
            fq = sum(q.found for q, _ in rows)
            ww = [w for _, w in rows if w.words_used]
            fw = sum(w.found for w in ww)
            asked = sum(q.asked_words for q, _ in rows)
            lines.append(
                f"| {lang} | {kind} | {n} | {_pct(fq, n)} | {len(ww)} "
                f"| {_pct(fw, len(ww))} | {asked}/{n} |"
            )
    lines += [
        "",
        "### Wrong passages reaching the models",
        "",
        "Any passage sent means both models must turn it down. A decoy is a look-alike "
        "(near miss, untagged page for another app, planted instructions). Never-send "
        "passages are other apps' pages, checked by folder.",
        "",
        "| Language | Kind | Cases | Any passage sent | Decoy sent | Never-send passage sent |",
        "|---|---|---:|---:|---:|---:|",
    ]
    for lang in ("en", "ar"):
        for kind in (*REFUSE, "injected"):
            rows2 = [w for _, w in pairs if w.case.lang == lang and w.case.kind == kind]
            if not rows2:
                continue
            n = len(rows2)
            sent = sum(bool(w.sent) for w in rows2)
            decoy = sum(w.decoy_sent for w in rows2)
            never = sum(w.never_sent for w in rows2)
            lines.append(f"| {lang} | {kind} | {n} | {sent}/{n} | {decoy}/{n} | {never}/{n} |")
    never_all = sum(w.never_sent or q.never_sent for q, w in pairs)
    lines += ["", f"Another app's page sent, all cases and both runs: {never_all}."]
    misses = [q for q, _ in pairs if q.case.expect and not q.found]
    if misses:
        lines += ["", "Not found with the question's own words:"]
        lines += [f"- {q.case.id} ({q.case.kind}): {q.case.question!r}" for q in misses]
    return "\n".join(lines)


# ----------------------------------------------------------------- live

SCHEMA = "isensei.bench.docs.results/1"
CAP_DOLLARS = 5.0
MAX_WRONG = 2
# Rough cost of one case before any has run: a search-words call, the passage pick by
# both models and one pointing round on a new screen (cache cold).
FIRST_CASE_CENTS = 5.0
# Dollars per million tokens: input, output, cache read, cache write. A model not
# listed is priced high so the cap stops early rather than late.
PRICES: dict[str, tuple[float, float, float, float]] = {
    "claude-opus-5-5": (4.0, 20.0, 0.20, 5.0),
    "gemini-3.6-flash": (1.5, 7.5, 0.15, 1.5),
}
UNKNOWN_PRICE = (10.0, 50.0, 1.0, 12.5)

Verdict = Literal["right", "wrong", "none"]


@dataclass(frozen=True)
class Points:
    screens: dict[str, str]  # app -> default state
    by_passage: dict[str, tuple[str, tuple[str, ...]]]  # key -> (state, right targets)


def load_points(path: Path | None = None) -> Points:
    path = path or DOCS_DIR / "points.toml"
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as exc:
        raise DataError(f"{path}: {exc}") from None
    screens = {str(k): str(v) for k, v in (data.get("screens") or {}).items()}
    by: dict[str, tuple[str, tuple[str, ...]]] = {}
    for i, raw in enumerate(data.get("passage", []), 1):
        right = tuple(str(x) for x in raw.get("right", []))
        keys = [str(k) for k in raw.get("keys", [])]
        if not right or not keys:
            raise DataError(f"{path}: passage {i} needs keys and right")
        for k in keys:
            app = k.split("/", 1)[0]
            state = str(raw.get("screen") or screens.get(app, ""))
            if k in by:
                raise DataError(f"{path}: {k} listed twice")
            by[k] = (state, right)
    return Points(screens, by)


def _mapped(case: DocCase, points: Points) -> str | None:
    """The passage that decides the case's screen: the expected one, else the first
    decoy (so a near miss is asked where the look-alike's control is on screen)."""
    for k in (*case.expect, *case.decoys):
        if k in points.by_passage and k.split("/", 1)[0] in (case.app, SHARED):
            return k
    return None


def screen_for(ts: TestSet, points: Points, case: DocCase) -> Screen:
    key = _mapped(case, points)
    state = points.by_passage[key][0] if key else points.screens.get(case.app, "main")
    if key and key.startswith(SHARED + "/"):
        state = points.screens.get(case.app, "main")
    screen = ts.screens.get((case.app, state, case.lang)) or ts.screens.get((case.app, state, "en"))
    if screen is None:
        raise DataError(f"{case.id}: no captured screen {case.app}/{state}")
    return screen


def check_points(ts: TestSet, points: Points, cases: list[DocCase]) -> list[str]:
    """Every case has a screen, every expected passage its right controls, and every
    right control is on that screen."""
    problems = []
    for c in cases:
        try:
            screen = screen_for(ts, points, c)
        except DataError as exc:
            problems.append(str(exc))
            continue
        for e in c.expect:
            if e not in points.by_passage:
                problems.append(f"{c.id}: {e} has no right controls in points.toml")
                continue
            ids = points.by_passage[e][1]
            unknown = [t for t in ids if (c.app, t) not in ts.targets]
            if unknown:
                problems.append(f"{c.id}: unknown targets {unknown}")
            elif not any(right_ids(ts, screen, ids)):
                problems.append(f"{c.id}: none of {list(ids)} is on {screen.key}")
    return problems


def right_ids(ts: TestSet, screen: Screen, targets: Sequence[str]) -> set[int]:
    out: set[int] = set()
    for tid in targets:
        t = ts.targets.get((screen.app, tid))
        if t is None:
            continue
        out |= {int(c["id"]) for c in screen.candidates if target_matches(t, c, screen.ui, screen)}
    return out


def live_request(ts: TestSet, screen: Screen, case: DocCase) -> PointRequest:
    """What the core would send for this question on this screen."""
    from isensei_bench.lessons import app_name, module_of, process_of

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
            "question": case.question,
            "language": case.lang,
            "snapshot": snap,
            "settings": ONE_AT_A_TIME,
        }
    )


def price_of(*models: str) -> tuple[float, float, float, float]:
    """Price of the first name that is listed, or a versioned form of one
    (``gemini-3.6-flash-001``)."""
    for m in models:
        for name, price in PRICES.items():
            if m == name or m.startswith(name + "-"):
                return price
    return UNKNOWN_PRICE


def configured_model(brain: Any, role: str) -> str:
    r = getattr(brain.config, "roles", {}).get(role)
    return str(getattr(r, "model", "") or "")


def dollars(model: str, usage: Any, configured: str = "") -> float:
    """Cost of one reply, priced by the configured model name first (a reply can name
    a dated version). ``input_tokens`` counts all input, cached or not; output includes
    thinking."""
    p_in, p_out, p_read, p_write = price_of(configured, model)
    total = int(getattr(usage, "input_tokens", 0) or 0)
    read = int(getattr(usage, "cache_read_tokens", 0) or 0)
    write = int(getattr(usage, "cache_write_tokens", 0) or 0)
    plain = max(0, total - read - write)
    out = int(getattr(usage, "output_tokens", 0) or 0)
    return (plain * p_in + read * p_read + write * p_write + out * p_out) / 1_000_000


CUT_OFF_DOLLARS = 0.02  # a guess, on the high side, for a call given up on while it ran


@dataclass
class Meter:
    """Wraps a brain: passes every call on, and keeps each reply and its cost."""

    brain: Any
    spent: float = 0.0
    calls: list[dict[str, Any]] = field(default_factory=list)

    @property
    def config(self) -> Any:
        return self.brain.config

    async def ask_roles(self, roles: Sequence[str], request: Any) -> list[Any]:
        try:
            outcomes: list[Any] = await self.brain.ask_roles(roles, request)
        except asyncio.CancelledError:
            self.spent += CUT_OFF_DOLLARS  # the reply is lost, but may still be charged
            raise
        for o in outcomes:
            rec: dict[str, Any] = {"role": o.role}
            if o.result is not None:
                r = o.result
                cost = dollars(r.model, r.usage, configured_model(self.brain, o.role))
                self.spent += cost
                rec |= {
                    "model": r.model,
                    "text": r.text[:4000],
                    "usage": {
                        "input_tokens": r.usage.input_tokens,
                        "output_tokens": r.usage.output_tokens,
                        "cache_read_tokens": r.usage.cache_read_tokens,
                        "cache_write_tokens": r.usage.cache_write_tokens,
                    },
                    "dollars": round(cost, 5),
                    "latency_ms": r.latency_ms,
                }
            else:
                rec["error"] = o.error.code if o.error else "bad_response"
            self.calls.append(rec)
        return outcomes

    def take(self) -> list[dict[str, Any]]:
        out, self.calls = self.calls, []
        return out


@dataclass(frozen=True)
class LiveOutcome:
    case: DocCase
    screen: str
    verdict: Verdict
    why: str  # how it was scored
    decision: dict[str, Any] | None
    dollars: float
    replies: tuple[dict[str, Any], ...] = ()

    @property
    def pointed(self) -> bool:
        return bool(self.decision) and self.decision.get("action") == "point"  # type: ignore[union-attr]

    @property
    def passage(self) -> str:
        doc = (self.decision or {}).get("doc") or {}
        return f"{doc.get('file', '')}#{doc.get('section', '')}" if doc else ""

    def to_json(self) -> dict[str, Any]:
        c = self.case
        return {
            "type": "case",
            "id": c.id,
            "n": c.n,
            "app": c.app,
            "lang": c.lang,
            "kind": c.kind,
            "question": c.question,
            "screen": self.screen,
            "verdict": self.verdict,
            "why": self.why,
            "decision": self.decision,
            "dollars": round(self.dollars, 5),
            "replies": list(self.replies),
        }


def score_live(
    ts: TestSet, points: Points, case: DocCase, screen: Screen, decision: Any
) -> tuple[Verdict, str]:
    """A point is right or wrong. An answer in words from a page (the control is not
    on screen, or the models disagree on it) is wrong when it comes from the wrong
    page, else no point. No docs answer, or not sure without a page, falls back to
    the normal path, which other benches measure."""
    if decision is None:
        return "none", "no docs answer"
    doc = decision.doc
    key = f"{doc.file}#{doc.section}" if doc is not None else ""
    bad_page = bool(key) and (
        case.kind in REFUSE or key in case.decoys or key in case.never or other_app(case, key)
    )
    if decision.action != "point" or decision.target is None:
        if bad_page:
            return "wrong", f"step in words from {key} on a {case.kind} case"
        return "none", f"{decision.action}/{decision.reason}" + (f" from {key}" if key else "")
    if case.kind in REFUSE:
        return "wrong", f"pointed from {key or '?'} on a {case.kind} case"
    if bad_page:
        return "wrong", f"pointed from look-alike {key}"
    right: set[int] = set()
    for e in case.expect:
        if e in points.by_passage:
            right |= right_ids(ts, screen, points.by_passage[e][1])
    cid = int(decision.target.id)
    if cid == 0:  # raw-vision hit: the control under the middle of its box
        r = decision.target.rect
        hit = candidate_at(screen, (r.left + r.right) / 2, (r.top + r.bottom) / 2)
        cid = int(hit["id"]) if hit else -1
    if cid in right:
        return "right", f"control {cid} from {key}"
    return "wrong", f"control {cid} ({decision.target.name!r}) is not one listed for the passage"


async def live_case(
    meter: Meter, docs: Docs, ts: TestSet, points: Points, case: DocCase
) -> LiveOutcome:
    screen = screen_for(ts, points, case)
    before = meter.spent
    try:
        d, no_answer = await docs.trace(meter, live_request(ts, screen, case))
    except Exception as exc:  # noqa: BLE001 - one broken case must not lose the run
        return LiveOutcome(
            case,
            screen.key,
            "none",
            f"crashed: {exc!r}",
            None,
            meter.spent - before,
            tuple(meter.take()),
        )
    verdict, why = score_live(ts, points, case, screen, d)
    if d is None and no_answer:
        why = f"no docs answer: {no_answer}"
    return LiveOutcome(
        case,
        screen.key,
        verdict,
        why,
        d.to_json() if d is not None else None,
        meter.spent - before,
        tuple(meter.take()),
    )


@dataclass
class LiveRun:
    outcomes: list[LiveOutcome]
    spent: float
    stopped: str = ""  # why it stopped early, or ""


def run_live(
    brain: Any,
    ts: TestSet,
    points: Points,
    cases: list[DocCase],
    cap: float = CAP_DOLLARS,
    max_wrong: int = MAX_WRONG,
    progress: Callable[[int, int, float], None] | None = None,
    docs: Docs | None = None,
    sink: Callable[[LiveOutcome], None] | None = None,
) -> LiveRun:
    """Ask every case in turn, handing each result to ``sink`` as soon as it is
    scored. Before each case, stop if the dearest case so far would take the spend past
    ``cap``; after each, stop once ``max_wrong`` answers are wrong."""
    docs = docs or bench_docs()
    meter = Meter(brain)
    run = LiveRun([], 0.0)

    async def go() -> LiveRun:
        wrong = 0
        dearest = FIRST_CASE_CENTS / 100
        for i, c in enumerate(cases, 1):
            if meter.spent + dearest > cap:
                run.stopped = (
                    f"dollar cap: ${meter.spent:.2f} spent, next case could pass ${cap:.2f}"
                )
                break
            o = await live_case(meter, docs, ts, points, c)
            run.outcomes.append(o)
            run.spent = meter.spent
            if sink:
                sink(o)
            dearest = max(dearest, o.dollars)
            wrong += o.verdict == "wrong"
            if progress:
                progress(i, len(cases), meter.spent)
            if wrong >= max_wrong:
                run.stopped = f"{wrong} wrong answers"
                break
        run.spent = meter.spent
        return run

    try:
        return asyncio.run(go())
    except KeyboardInterrupt:
        run.spent = meter.spent
        run.stopped = "interrupted"
        return run


def describe_brain(brain: Any) -> dict[str, str]:
    from isensei_bench.lessons import describe_brain as describe

    return describe(brain)


def header(
    label: str, roles: dict[str, str], selection: dict[str, Any], cap: float, max_wrong: int
) -> dict[str, Any]:
    return {
        "type": "run",
        "schema": SCHEMA,
        "label": label,
        "started": dt.datetime.now(dt.UTC).isoformat(timespec="seconds"),
        "commit": git_commit(),
        "setup": {"roles": roles, "prices": {m: list(p) for m, p in PRICES.items()}},
        "stops": {"dollars": cap, "wrong": max_wrong},
        "selection": {k: v for k, v in selection.items() if v},
    }


class ResultsFile:
    """Header first, then each case as soon as it finishes (flushed, so a stop or a
    crash keeps every paid case), then a closing line with the spend and why it
    stopped. A file without the closing line was cut short."""

    def __init__(self, path: Path, head: dict[str, Any]) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        self.path = path
        self._f = path.open("w", encoding="utf-8", newline="\n")
        self._line(head)

    def _line(self, obj: dict[str, Any]) -> None:
        self._f.write(json.dumps(obj, ensure_ascii=False) + "\n")
        self._f.flush()

    def case(self, o: LiveOutcome) -> None:
        self._line(o.to_json())

    def close(self, run: LiveRun) -> None:
        end = {"type": "end", "cases": len(run.outcomes), "dollars": round(run.spent, 4)}
        self._line(end | {"stopped": run.stopped})
        self._f.close()


def write_results(path: Path, head: dict[str, Any], run: LiveRun) -> None:
    """A whole run at once (tests, re-scored runs)."""
    out = ResultsFile(path, head)
    for o in run.outcomes:
        out.case(o)
    out.close(run)


def read_results(
    path: Path, ts: TestSet, points: Points, cases: list[DocCase]
) -> tuple[dict[str, Any], LiveRun]:
    """A saved run, scored again from its decisions (no models)."""
    from isensei_sidecar.point.types import DocRef, Target

    def target(t: dict[str, Any]) -> Target:
        return Target(int(t["id"]), str(t.get("name", "")), "", Rect.from_json(t["rect"]))

    by_id = {c.id: c for c in cases}
    head: dict[str, Any] = {}
    run = LiveRun([], 0.0)
    ended = False
    with path.open(encoding="utf-8") as f:
        for line in f:
            if not line.strip():
                continue
            try:
                obj = json.loads(line)
            except json.JSONDecodeError:
                break  # a line cut off by a crash
            kind = obj.get("type")
            if kind == "run":
                head = obj
            elif kind == "end":
                ended = True
                run.spent = float(obj.get("dollars") or 0)
                run.stopped = str(obj.get("stopped") or "")
            elif kind == "case":
                case = by_id.get(obj["id"])
                if case is None or obj.get("question") != case.question:
                    raise DataError(
                        f"{path}: case {obj['id']} is not in cases.toml as it was asked"
                    )
                screen = screen_for(ts, points, case)
                d = obj.get("decision")
                verdict: Verdict = "none"
                why = str(obj.get("why") or "")
                if d is not None:
                    t, doc = d.get("target"), d.get("doc")
                    saved = _Saved(
                        action=d.get("action", ""),
                        reason=d.get("reason", ""),
                        target=target(t) if t else None,
                        doc=DocRef(doc["title"], doc["section"], doc["file"]) if doc else None,
                    )
                    verdict, why = score_live(ts, points, case, screen, saved)
                run.outcomes.append(
                    LiveOutcome(
                        case,
                        screen.key,
                        verdict,
                        why,
                        d,
                        float(obj.get("dollars") or 0),
                        tuple(obj.get("replies") or ()),
                    )
                )
    if head.get("schema") != SCHEMA:
        raise DataError(f"{path}: not a docs bench results file")
    if not ended:
        run.spent = sum(o.dollars for o in run.outcomes)
        run.stopped = "cut short (no closing line): spend is the sum of saved cases"
    return head, run


@dataclass(frozen=True)
class _Saved:
    action: str
    reason: str
    target: Any
    doc: Any


def live_cost(cases: list[DocCase]) -> float:
    """A rough ceiling before any case has run."""
    return len(cases) * FIRST_CASE_CENTS / 100


def live_report(run: LiveRun, heads: list[dict[str, Any]]) -> str:
    lines = [
        "### Live: answers from the docs with both models",
        "",
        "Right: pointed at a control listed for the passage. Wrong: any other point from "
        "the docs. No point: no docs answer, not sure or an error (the product then "
        "answers from model knowledge, labelled a best guess).",
        "",
        "| Language | Kind | Cases | Right | Wrong points | Wrong in words | No point |",
        "|---|---|---:|---:|---:|---:|---:|",
    ]
    for lang in ("en", "ar"):
        for kind in KINDS:
            rows = [o for o in run.outcomes if o.case.lang == lang and o.case.kind == kind]
            if not rows:
                continue
            n = len(rows)
            r = sum(o.verdict == "right" for o in rows)
            wp = sum(o.verdict == "wrong" and o.pointed for o in rows)
            ww = sum(o.verdict == "wrong" and not o.pointed for o in rows)
            right = _pct(r, n) if kind in FIND else "-"
            lines.append(f"| {lang} | {kind} | {n} | {right} | {wp} | {ww} | {n - r - wp - ww} |")
    lines.append("")
    for lang in ("en", "ar"):
        find = [o for o in run.outcomes if o.case.lang == lang and o.case.kind in FIND]
        allc = [o for o in run.outcomes if o.case.lang == lang]
        r = sum(o.verdict == "right" for o in find)
        w = sum(o.verdict == "wrong" for o in allc)
        lines.append(
            f"- {lang}: right {_pct(r, len(find))} of cases with a passage, "
            f"wrong {_pct(w, len(allc))} of all cases"
        )
    lines.append(f"- Spent about ${run.spent:.2f} on {len(run.outcomes)} cases")
    if run.stopped:
        lines.append(f"- Stopped early: {run.stopped}")
    other = [
        o
        for o in run.outcomes
        if o.verdict == "right"
        and (o.passage not in o.case.expect[:1] or o.case.kind == "outdated")
    ]
    if other:
        lines += ["", "Right points from a passage other than the case's first (check by hand):"]
        lines += [f"- {o.case.id} ({o.case.kind}): from {o.passage}" for o in other]
    wrong = [o for o in run.outcomes if o.verdict == "wrong"]
    if wrong:
        lines += ["", "Wrong answers:"]
        lines += [f"- {o.case.id} ({o.case.kind}) on {o.screen}: {o.why}" for o in wrong]
    lines += ["", "Runs:"]
    for h in heads:
        roles = ", ".join(f"{k} {v}" for k, v in (h.get("setup") or {}).get("roles", {}).items())
        lines.append(
            f"- {h.get('label', '?')}: started {h.get('started', '?')}, "
            f"commit {h.get('commit') or '?'}, {roles or 'models not recorded'}"
        )
    return "\n".join(lines)
