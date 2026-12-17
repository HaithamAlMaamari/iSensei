"""Docs bench: does the right passage of a team's how-to pages reach the models?

Pages live in ``pointing/docs/pages/<app>/``, questions in ``pointing/docs/cases.toml``.
Free, no models: it runs the product's own search (``Docs.find``) with the picker's
search words played back from the case file, and counts how often the passage that
answers the question is among those sent to the models. Whether both models then agree
on that passage, and on the control, needs a live run.
"""

from __future__ import annotations

import asyncio
import json
import tomllib
from dataclasses import dataclass
from pathlib import Path

from isensei_sidecar.docs import Docs, Library
from isensei_sidecar.docs.library import app_fits
from isensei_sidecar.docs.search import Hit
from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.replay import ReplayBrain
from isensei_sidecar.point.types import PointRequest, Snapshot

from isensei_bench.load import DATA_DIR, DataError

DOCS_DIR = DATA_DIR / "docs"
PAGES_DIR = DOCS_DIR / "pages"
KINDS = ("same_language", "cross_language", "no_doc", "wrong_app")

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
    search_en: str = ""
    search_ar: str = ""

    @property
    def id(self) -> str:
        return f"{self.n:03d}-{self.app}-{self.lang}"


def load_cases(path: Path | None = None) -> list[DocCase]:
    path = path or DOCS_DIR / "cases.toml"
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as exc:
        raise DataError(f"{path}: {exc}") from None
    out = []
    allowed = {"app", "lang", "question", "expect", "kind", "search_en", "search_ar"}
    for i, raw in enumerate(data.get("case", []), 1):
        unknown = set(raw) - allowed
        if unknown:
            raise DataError(f"case {i}: unknown keys {sorted(unknown)}")
        case = DocCase(
            n=i,
            app=str(raw["app"]),
            lang=str(raw["lang"]),
            question=str(raw["question"]),
            expect=tuple(str(x) for x in raw.get("expect", [])),
            kind=str(raw["kind"]),
            search_en=str(raw.get("search_en", "")),
            search_ar=str(raw.get("search_ar", "")),
        )
        if case.app not in APPS or case.lang not in ("en", "ar") or case.kind not in KINDS:
            raise DataError(f"case {i}: bad app, lang or kind")
        if bool(case.expect) != (case.kind in ("same_language", "cross_language")):
            raise DataError(f"case {i}: only same_language and cross_language cases expect")
        out.append(case)
    return out


def check_expectations(cases: list[DocCase], docs: Docs) -> list[str]:
    """Every expected passage exists in the sample pages."""
    known = {f"{p.file}#{p.section}" for p in docs.library.index().passages}
    return [f"{c.id}: no passage {e}" for c in cases for e in c.expect if e not in known]


def bench_docs() -> Docs:
    return Docs(Library([PAGES_DIR]))


def _request(case: DocCase) -> PointRequest:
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


@dataclass(frozen=True)
class DocOutcome:
    case: DocCase
    sent: tuple[str, ...]  # passages sent to the models, "<file>#<section>"
    asked_words: bool  # the product would ask the picker for search words
    wrong_app: bool  # a page for another app was sent

    @property
    def found(self) -> bool:
        return any(e in self.sent for e in self.case.expect)


def _key(h: Hit) -> str:
    return f"{h.passage.file}#{h.passage.section}"


def run_case(docs: Docs, case: DocCase, with_words: bool = True) -> DocOutcome:
    words = {"en": case.search_en, "ar": case.search_ar} if with_words else {}
    brain = ReplayBrain({"picker": [json.dumps(words, ensure_ascii=False)]})
    hits, rounds = asyncio.run(docs.find(brain, _request(case), "picker"))
    process, module, app = APPS[case.app]
    wrong = any(not app_fits(h.passage.apps, process, module, app) for h in hits)
    return DocOutcome(case, tuple(_key(h) for h in hits), bool(rounds), wrong)


def report(outcomes_q: list[DocOutcome], outcomes_w: list[DocOutcome]) -> str:
    """Markdown: per language and kind, how often the right passage reaches the models,
    with the question's words only and with the picker's search words."""
    lines = [
        "| Language | Kind | Cases | Right passage sent (question only) "
        "| Right passage sent (with search words) | Asked for search words |",
        "|---|---|---:|---:|---:|---:|",
    ]
    groups: dict[tuple[str, str], list[tuple[DocOutcome, DocOutcome]]] = {}
    for q, w in zip(outcomes_q, outcomes_w, strict=True):
        groups.setdefault((q.case.lang, q.case.kind), []).append((q, w))
    for lang in ("en", "ar"):
        for kind in KINDS[:2]:
            rows = groups.get((lang, kind), [])
            if not rows:
                continue
            n = len(rows)
            fq = sum(q.found for q, _ in rows)
            fw = sum(w.found for _, w in rows)
            asked = sum(w.asked_words for _, w in rows)
            lines.append(
                f"| {lang} | {kind} | {n} | {fq}/{n} ({100 * fq / n:.0f}%) "
                f"| {fw}/{n} ({100 * fw / n:.0f}%) | {asked}/{n} |"
            )
    lines.append("")
    lines.append(
        "| Language | Kind | Cases | Passages sent anyway (models must answer null) "
        "| Page for another app sent |"
    )
    lines.append("|---|---|---:|---:|---:|")
    for lang in ("en", "ar"):
        for kind in KINDS[2:]:
            rows = groups.get((lang, kind), [])
            if not rows:
                continue
            n = len(rows)
            sent = sum(bool(w.sent) for _, w in rows)
            leak = sum(w.wrong_app for _, w in rows)
            lines.append(f"| {lang} | {kind} | {n} | {sent}/{n} | {leak}/{n} |")
    misses = [
        w for _, w in zip(outcomes_q, outcomes_w, strict=True) if w.case.expect and not w.found
    ]
    if misses:
        lines.append("")
        lines.append("Missed (with search words):")
        for w in misses:
            lines.append(f"- {w.case.id}: {w.case.question!r}, sent {list(w.sent)}")
    return "\n".join(lines)
