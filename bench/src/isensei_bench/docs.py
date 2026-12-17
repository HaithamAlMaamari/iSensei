"""Docs bench: does the right passage of a team's how-to pages reach the models, and
which wrong ones do?

Pages live in ``pointing/docs/pages/<app>/`` (``shared/`` for pages that name no app),
questions in ``pointing/docs/cases.toml``. Free, no models: it runs the product's own
search (``Docs.find``). Search words the picker would write are played back from the
case file where a case has them, and results with them are reported apart from the
question's own words. Whether both models then agree on the right passage, turn down
the wrong ones, and agree on the control needs a live run.
"""

from __future__ import annotations

import asyncio
import json
import tomllib
from dataclasses import dataclass
from pathlib import Path

from isensei_sidecar.docs import Docs, Library
from isensei_sidecar.docs.answer import doc_request
from isensei_sidecar.docs.search import Hit
from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.replay import ReplayBrain
from isensei_sidecar.point.types import PointRequest, Snapshot

from isensei_bench.load import DATA_DIR, DataError

DOCS_DIR = DATA_DIR / "docs"
PAGES_DIR = DOCS_DIR / "pages"
SHARED = "shared"  # pages that name no app
FIND = ("same_language", "cross_language", "paraphrase", "outdated", "injected")
REFUSE = ("no_doc", "near_miss", "untagged_other_app", "wrong_app")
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
        if case.kind in ("near_miss", "untagged_other_app", "injected") and not case.decoys:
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
