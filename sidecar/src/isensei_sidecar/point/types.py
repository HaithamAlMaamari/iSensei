"""What the pointing step takes in and gives back.

Input mirrors what WP2 (`see`) produces: the numbered candidate list exactly as
`see::types::Candidate` serialises, plus the window image. Output says whether to
point, at which candidate, what to say, and why.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, Literal

from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.image import Bitmap, ImageError
from isensei_sidecar.point.image import from_json as image_from_json

Language = Literal["ar", "en"]
Action = Literal["point", "none", "not_sure", "cannot_see", "error"]
RiskKind = Literal["delete", "send", "pay"]
RISK_KINDS: tuple[RiskKind, ...] = ("delete", "send", "pay")

# WP2 statuses where pointing is allowed.
READABLE = ("ok", "text_only")
MAX_QUESTION_CHARS = 2000
MAX_CANDIDATES = 600


class RequestError(ValueError):
    pass


def _str(obj: dict[str, Any], key: str, default: str = "") -> str:
    v = obj.get(key, default)
    return v if isinstance(v, str) else default


def _strs(obj: dict[str, Any], key: str) -> tuple[str, ...]:
    v = obj.get(key) or []
    return tuple(s for s in v if isinstance(s, str)) if isinstance(v, list) else ()


@dataclass(frozen=True)
class Candidate:
    """One numbered mark (from `see`). Rect is physical screen pixels."""

    id: int
    control_type: str
    name: str
    rect: Rect
    source: str = "uia"
    nearby_text: tuple[str, ...] = ()
    containers: tuple[str, ...] = ()
    ocr_text: str | None = None
    value: str | None = None
    automation_id: str = ""
    enabled: bool = True
    actionable: bool = True
    masked: bool = False

    @classmethod
    def from_json(cls, obj: Any) -> Candidate:
        if not isinstance(obj, dict):
            raise RequestError("each candidate must be an object")
        cid = obj.get("id")
        if not isinstance(cid, int) or isinstance(cid, bool) or cid < 1:
            raise RequestError("candidate 'id' must be a positive whole number")
        try:
            rect = Rect.from_json(obj.get("rect"))
        except ValueError as exc:
            raise RequestError(f"candidate {cid}: {exc}") from None
        ocr, value = obj.get("ocr_text"), obj.get("value")
        return cls(
            id=cid,
            control_type=_str(obj, "control_type"),
            name=_str(obj, "name"),
            rect=rect,
            source=_str(obj, "source", "uia"),
            nearby_text=_strs(obj, "nearby_text"),
            containers=_strs(obj, "containers"),
            ocr_text=ocr if isinstance(ocr, str) else None,
            value=value if isinstance(value, str) and not obj.get("masked") else None,
            automation_id=_str(obj, "automation_id"),
            enabled=obj.get("enabled", True) is not False,
            actionable=obj.get("actionable", True) is not False,
            masked=obj.get("masked") is True,
        )

    def brief(self) -> dict[str, Any]:
        return {"id": self.id, "name": self.name, "control_type": self.control_type}


@dataclass(frozen=True)
class Control:
    """Any real element on screen (UIA node or OCR line) a raw point may land on."""

    name: str
    control_type: str
    rect: Rect

    @classmethod
    def from_json(cls, obj: Any) -> Control:
        if not isinstance(obj, dict):
            raise RequestError("each control must be an object")
        try:
            rect = Rect.from_json(obj.get("rect"))
        except ValueError as exc:
            raise RequestError(f"control: {exc}") from None
        return cls(_str(obj, "name"), _str(obj, "control_type"), rect)


@dataclass(frozen=True)
class Snapshot:
    status: str
    window: Rect
    candidates: tuple[Candidate, ...]
    image: Bitmap | None
    rtl_layout: bool = False
    controls: tuple[Control, ...] = ()
    process: str = ""  # the app's process name, e.g. "soffice.bin" (picks its lessons)
    app: str = ""  # the app's name for people and models, e.g. "LibreOffice Calc", "mspaint"
    module: str = ""  # which app of a shared process ("calc", "writer"); usually empty

    def to_image(self, r: Rect) -> Rect:
        """Screen rect -> image pixels."""
        return r.offset(-self.window.left, -self.window.top)

    @classmethod
    def from_json(cls, obj: Any) -> Snapshot:
        if not isinstance(obj, dict):
            raise RequestError("snapshot must be an object")
        status = _str(obj, "status")
        if not status:
            raise RequestError("snapshot needs a 'status'")
        window = obj.get("window") or {}
        if not isinstance(window, dict):
            raise RequestError("snapshot 'window' must be an object")
        try:
            wrect = Rect.from_json(window.get("rect")) if window.get("rect") else Rect(0, 0, 0, 0)
        except ValueError as exc:
            raise RequestError(f"window: {exc}") from None
        raw_c = obj.get("candidates") or []
        if not isinstance(raw_c, list):
            raise RequestError("'candidates' must be a list")
        if len(raw_c) > MAX_CANDIDATES:
            raise RequestError(f"at most {MAX_CANDIDATES} candidates")
        candidates = tuple(Candidate.from_json(c) for c in raw_c)
        if len({c.id for c in candidates}) != len(candidates):
            raise RequestError("candidate ids must be unique")
        raw_ctl = obj.get("controls") or []
        if not isinstance(raw_ctl, list):
            raise RequestError("'controls' must be a list")
        controls = tuple(Control.from_json(c) for c in raw_ctl[:2000])
        image = None
        if obj.get("image") is not None:
            try:
                image = image_from_json(obj["image"])
            except ImageError as exc:
                raise RequestError(str(exc)) from None
        if wrect.is_empty() and image is not None:
            wrect = Rect(0, 0, image.width, image.height)
        return cls(
            status=status,
            window=wrect,
            candidates=candidates,
            image=image,
            rtl_layout=window.get("rtl_layout") is True,
            controls=controls,
            process=_str(window, "process")[:260],
            app=_str(window, "app")[:100],
            module=_str(window, "module")[:32].casefold(),
        )


@dataclass(frozen=True)
class PointSettings:
    """Knobs for the agreement rule. Defaults follow the accuracy-first design."""

    picker: str = "picker"
    checker: str | None = "checker"  # None: single-model mode (stricter)
    grounder: str | None = "grounder"  # None: no raw-vision fallback
    zoom: bool = True
    # Point at a recorded lesson's control without asking the models when exactly one
    # control on screen fits its description. Off: both models must agree on every
    # point, lessons included. Kept as a switch so the bench can measure it.
    lesson_exact: bool = False
    # Ask what will most likely be asked next while the models still answer, and drop it if
    # it turns out not to be needed. The questions and the rule stay the same.
    ahead: bool = True

    @classmethod
    def from_json(cls, obj: Any) -> PointSettings:
        if obj is None:
            return cls()
        if not isinstance(obj, dict):
            raise RequestError("settings must be an object")
        unknown = set(obj) - {"picker", "checker", "grounder", "zoom", "lesson_exact", "ahead"}
        if unknown:
            raise RequestError(f"unknown settings {sorted(unknown)}")
        d = cls()

        def role(key: str, default: str | None, optional: bool) -> str | None:
            v = obj.get(key, default)
            if v is None and optional:
                return None
            if not isinstance(v, str) or not v:
                raise RequestError(f"settings.{key} must be a role name")
            return v

        picker = role("picker", d.picker, optional=False)
        assert picker is not None  # noqa: S101 - narrowed above
        zoom = obj.get("zoom", d.zoom)
        if not isinstance(zoom, bool):
            raise RequestError("settings.zoom must be true or false")
        lesson_exact = obj.get("lesson_exact", d.lesson_exact)
        if not isinstance(lesson_exact, bool):
            raise RequestError("settings.lesson_exact must be true or false")
        ahead = obj.get("ahead", d.ahead)
        if not isinstance(ahead, bool):
            raise RequestError("settings.ahead must be true or false")
        return cls(
            picker=picker,
            checker=role("checker", d.checker, optional=True),
            grounder=role("grounder", d.grounder, optional=True),
            zoom=zoom,
            lesson_exact=lesson_exact,
            ahead=ahead,
        )


MAX_GUIDE_STEPS = 30


@dataclass(frozen=True)
class DoneStep:
    """One step the person has done in a step-by-step guide."""

    name: str  # the control they pressed, or the words of a step that has none
    control_type: str = ""  # "" for a step in words (a shortcut key, a page's step)
    typed: bool = False  # they typed into it as well


@dataclass(frozen=True)
class Guide:
    """Where a step-by-step guide is. Sent from the second step on."""

    steps: tuple[DoneStep, ...]  # oldest first
    lesson: str = ""  # id of the recorded lesson being followed
    lesson_step: int = 0  # the lesson's step the person did last, 1-based
    doc_file: str = ""  # the how-to page being followed
    doc_section: str = ""
    # Both models have said that the person wants something done, not just to get to a place.
    is_task: bool = False

    @classmethod
    def from_json(cls, obj: Any) -> Guide | None:
        if obj is None:
            return None
        if not isinstance(obj, dict):
            raise RequestError("'guide' must be an object")
        raw = obj.get("steps")
        if not isinstance(raw, list) or not raw or not all(isinstance(s, dict) for s in raw):
            raise RequestError("'guide.steps' must be a list of the steps done so far")
        lesson, doc = obj.get("lesson") or {}, obj.get("doc") or {}
        if not isinstance(lesson, dict) or not isinstance(doc, dict):
            raise RequestError("'guide.lesson' and 'guide.doc' must be objects")
        at = lesson.get("step", 0)
        if not isinstance(at, int) or isinstance(at, bool) or at < 0:
            raise RequestError("'guide.lesson.step' must be a whole number")
        return cls(
            steps=tuple(
                DoneStep(_str(s, "name"), _str(s, "control_type"), s.get("typed") is True)
                for s in raw[-MAX_GUIDE_STEPS:]
            ),
            lesson=_str(lesson, "id"),
            lesson_step=at,
            doc_file=_str(doc, "file"),
            doc_section=_str(doc, "section"),
            is_task=obj.get("is_task") is True,
        )


@dataclass(frozen=True)
class PointRequest:
    question: str
    snapshot: Snapshot
    language: Language | None = None  # None: detect from the question
    settings: PointSettings = field(default_factory=PointSettings)
    # A recorded lesson's small picture of the control being looked for. Set only when
    # a lesson step asks the models to find its control; never read from JSON.
    reference: Bitmap | None = None
    # Text the models read before the question: a passage from the team's how-to pages.
    # Set only when docs answer; never read from JSON.
    context: str = ""
    # Set while guiding step by step: the models then also say when the task is done.
    guide: Guide | None = None
    # The person asked to be guided, also at the first question. Not told to the models.
    guiding: bool = False

    @classmethod
    def from_json(cls, obj: Any) -> PointRequest:
        if not isinstance(obj, dict):
            raise RequestError("request must be an object")
        q = obj.get("question")
        if not isinstance(q, str) or not q.strip():
            raise RequestError("'question' must be non-empty text")
        if len(q) > MAX_QUESTION_CHARS:
            raise RequestError(f"'question' is longer than {MAX_QUESTION_CHARS} characters")
        lang = obj.get("language")
        if lang is not None and lang not in ("ar", "en"):
            raise RequestError("'language' must be 'ar' or 'en'")
        return cls(
            question=q.strip(),
            snapshot=Snapshot.from_json(obj.get("snapshot")),
            language=lang,
            settings=PointSettings.from_json(obj.get("settings")),
            guide=Guide.from_json(obj.get("guide")),
            guiding=obj.get("guiding") is True,
        )


@dataclass(frozen=True)
class Pick:
    """One model's reading of one round."""

    role: str
    box: int | None = None
    answer: str = ""
    risk: tuple[RiskKind, ...] = ()
    confidence: str = "low"
    unmarked_visible: bool = False
    also_ok: tuple[int, ...] = ()  # runoff: other proposed boxes it says would also work
    lesson: str | None = None  # lesson round only: the lesson id it picked, if any
    lesson_step: int | None = None  # lesson_step round only: the step it picked, 1-based
    done: bool = False  # guide only: it says the person has finished the task
    size: tuple[int | None, int | None] | None = None  # size round only: columns, rows
    goal: str = ""  # arrival round only: "place" or "task"
    step_in_words: bool = False  # guide only: its answer is a step without a control
    error: str | None = None  # adapter error code, or "bad_reply"
    model: str = ""
    latency_ms: int = 0
    input_tokens: int | None = None
    output_tokens: int | None = None
    cache_read_tokens: int | None = None
    cache_write_tokens: int | None = None

    @property
    def ok(self) -> bool:
        return self.error is None

    def to_json(self) -> dict[str, Any]:
        out: dict[str, Any] = {
            "role": self.role,
            "model": self.model,
            "box": self.box,
            "confidence": self.confidence,
            "risk": list(self.risk),
            "unmarked_visible": self.unmarked_visible,
            "also_ok": list(self.also_ok),
            "error": self.error,
            "latency_ms": self.latency_ms,
            "usage": {
                "input_tokens": self.input_tokens,
                "output_tokens": self.output_tokens,
                "cache_read_tokens": self.cache_read_tokens,
                "cache_write_tokens": self.cache_write_tokens,
            },
        }
        if self.lesson is not None:
            out["lesson"] = self.lesson
        if self.lesson_step is not None:
            out["lesson_step"] = self.lesson_step
        if self.done:
            out["done"] = True
        if self.goal:
            out["goal"] = self.goal
        if self.step_in_words:
            out["step_in_words"] = True
        return out


@dataclass(frozen=True)
class Round:
    kind: Literal[
        "lesson",
        "lesson_step",
        "docs_search",
        "docs",
        "full",
        "zoom",
        "runoff",
        "ground",
        "verify",
        "arrival",
        "size",
    ]
    picks: tuple[Pick, ...]
    candidate_ids: tuple[int, ...] = ()
    point: tuple[int, int] | None = None  # grounder only, screen pixels
    overlap_ms: int = 0  # of its time, how much ran beside other rounds

    @property
    def latency_ms(self) -> int:
        return max((p.latency_ms for p in self.picks), default=0)

    def to_json(self) -> dict[str, Any]:
        out: dict[str, Any] = {
            "kind": self.kind,
            "picks": [p.to_json() for p in self.picks],
            "candidates_shown": len(self.candidate_ids),
        }
        if self.point is not None:
            out["point"] = {"x": self.point[0], "y": self.point[1]}
        if self.overlap_ms:
            out["overlap_ms"] = self.overlap_ms
        return out


@dataclass(frozen=True)
class Target:
    """What to point at. ``id`` is the candidate's mark number, 0 for a raw-vision hit
    on a control that had no mark."""

    id: int
    name: str
    control_type: str
    rect: Rect
    enabled: bool = True

    def to_json(self) -> dict[str, Any]:
        return {
            "id": self.id,
            "name": self.name,
            "control_type": self.control_type,
            "rect": self.rect.to_json(),
            "enabled": self.enabled,
        }


@dataclass(frozen=True)
class LessonStep:
    """Which recorded lesson an answer came from, and which of its steps."""

    id: str
    title: str  # in the question's language
    step: int  # 1-based
    steps: int

    def to_json(self) -> dict[str, Any]:
        return {"id": self.id, "title": self.title, "step": self.step, "steps": self.steps}


@dataclass(frozen=True)
class DocRef:
    """Which of the team's how-to pages an answer came from."""

    title: str  # the page's title
    section: str  # the heading of the passage, or ""
    file: str  # path inside its docs folder

    def to_json(self) -> dict[str, Any]:
        return {"title": self.title, "section": self.section, "file": self.file}


@dataclass(frozen=True)
class Decision:
    action: Action
    language: Language
    reason: str  # machine-readable, for the UI's wording (see README)
    target: Target | None = None
    explanation: str = ""  # the model's words, in the question's language
    risk: tuple[RiskKind, ...] = ()
    alternatives: tuple[dict[str, Any], ...] = ()
    less_sure: bool = False  # raw-vision fallback was used
    best_guess: bool = True  # model knowledge only (no lesson or docs behind it)
    rounds: tuple[Round, ...] = ()
    source: Literal["model", "lesson", "docs"] = "model"
    lesson: LessonStep | None = None
    doc: DocRef | None = None
    done: bool = False  # guide only: both models say the task is finished
    # The explanation is a step the person can do (a shortcut key, a lesson's step whose
    # control isn't on screen), not a reason why there is nothing to point at.
    step_in_words: bool = False
    is_task: bool = False  # guide only: send it back as `guide.is_task` with the next steps

    @property
    def latency_ms(self) -> int:
        """How long the models took. Roles in one round run at once, so a round takes as
        long as its slowest role."""
        return sum(r.latency_ms - r.overlap_ms for r in self.rounds)

    def to_json(self) -> dict[str, Any]:
        picks = [p for r in self.rounds for p in r.picks]
        return {
            **({"done": True} if self.done else {}),
            **({"step_in_words": True} if self.step_in_words else {}),
            **({"is_task": True} if self.is_task else {}),
            "action": self.action,
            "language": self.language,
            "reason": self.reason,
            "target": self.target.to_json() if self.target else None,
            "explanation": self.explanation,
            "risk": {"risky": bool(self.risk), "kinds": list(self.risk)},
            "alternatives": list(self.alternatives),
            "less_sure": self.less_sure,
            "best_guess": self.best_guess,
            "source": self.source,
            "lesson": self.lesson.to_json() if self.lesson else None,
            "doc": self.doc.to_json() if self.doc else None,
            "rounds": [r.to_json() for r in self.rounds],
            "latency_ms": self.latency_ms,
            "usage": {
                "input_tokens": sum(p.input_tokens or 0 for p in picks),
                "output_tokens": sum(p.output_tokens or 0 for p in picks),
                "cache_read_tokens": sum(p.cache_read_tokens or 0 for p in picks),
                "cache_write_tokens": sum(p.cache_write_tokens or 0 for p in picks),
            },
        }
