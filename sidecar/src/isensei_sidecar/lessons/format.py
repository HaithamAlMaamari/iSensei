"""The lesson file: one folder per lesson, a ``lesson.toml`` and one small PNG per step.

A lesson stores what each target *is* (name, type, ID, the groups it sits in, nearby
text, a small picture), never where it was on screen. Unknown keys are refused, so a
coordinate cannot sneak in, and lessons shared by others are checked the same way.

Example: ``docs/lessons.md``.
"""

from __future__ import annotations

import json
import re
import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Literal

from isensei_sidecar.point.types import RISK_KINDS, Language, RiskKind

FORMAT = 1
LESSON_FILE = "lesson.toml"
LANGUAGES: tuple[Language, ...] = ("en", "ar")

Action = Literal["click", "double_click", "right_click", "type", "key"]
ACTIONS: tuple[Action, ...] = ("click", "double_click", "right_click", "type", "key")
NEEDS_TARGET: frozenset[str] = frozenset({"click", "double_click", "right_click", "type"})

MAX_STEPS = 60
MAX_TEXT = 300
MAX_NAME = 200
MAX_LIST = 8
MAX_QUESTIONS = 12

_ID = re.compile(r"^[a-z0-9][a-z0-9-]{0,63}$")
_IMAGE = re.compile(r"^step-[0-9]{1,3}\.png$")
_KEYS = re.compile(r"^[A-Za-z0-9+ ]{1,40}$")
_DATE = re.compile(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$")


class LessonError(ValueError):
    """A lesson file that cannot be used. The message names the file and the problem."""


@dataclass(frozen=True)
class TargetSpec:
    """What a step's control is, as the app reported it when the lesson was recorded."""

    name: str
    control_type: str
    automation_id: str = ""
    containers: tuple[str, ...] = ()
    nearby_text: tuple[str, ...] = ()
    image: str | None = None  # file name in the lesson folder, e.g. "step-1.png"
    # Was this control on screen when the recording started? A menu item that only
    # shows once its menu is open was not, so seeing it proves the person got that far.
    # None: not known (a hand-written lesson).
    shown_at_start: bool | None = None
    # A password or other secret field: its picture is greyed and it is never typed into
    # on the person's behalf (nothing is), only named.
    sensitive: bool = False


@dataclass(frozen=True)
class Step:
    action: Action
    say: dict[str, str]  # language -> what to tell the person
    target: TargetSpec | None = None
    keys: str = ""  # for "key" steps, e.g. "Ctrl+S"
    risk: tuple[RiskKind, ...] = ()

    def text(self, language: Language) -> str:
        """The step's words in ``language``, or the other language if missing."""
        return self.say.get(language) or next((t for t in self.say.values() if t), "")


@dataclass(frozen=True)
class Lesson:
    id: str
    app_name: str
    process: str
    title: dict[str, str]
    steps: tuple[Step, ...]
    questions: dict[str, tuple[str, ...]] = field(default_factory=dict)
    ui_language: str = ""
    recorded: str = ""
    # Which app of a shared process ("calc" for LibreOffice Calc); empty for most apps.
    module: str = ""
    folder: Path | None = None

    def title_in(self, language: Language) -> str:
        return self.title.get(language) or next((t for t in self.title.values() if t), self.id)

    def image_path(self, step: Step) -> Path | None:
        """The step's picture, if it is a plain file in the lesson folder. A link is
        refused: a shared lesson must not point at another picture on this computer."""
        if self.folder is None or step.target is None or step.target.image is None:
            return None
        path = self.folder / step.target.image
        if path.is_symlink() or not path.is_file():
            return None
        return path


# ----------------------------------------------------------------- reading


def _check_keys(table: dict[str, Any], allowed: set[str], where: str) -> None:
    unknown = sorted(set(table) - allowed)
    if unknown:
        raise LessonError(f"{where}: unknown key(s) {unknown}")


def _text(obj: Any, where: str, limit: int = MAX_TEXT, required: bool = False) -> str:
    if obj is None and not required:
        return ""
    if not isinstance(obj, str):
        raise LessonError(f"{where} must be text")
    text = obj.strip()
    if required and not text:
        raise LessonError(f"{where} must not be empty")
    if len(text) > limit:
        raise LessonError(f"{where} is longer than {limit} characters")
    return text


def _texts(obj: Any, where: str, limit: int = MAX_LIST, each: int = MAX_NAME) -> tuple[str, ...]:
    if obj is None:
        return ()
    if not isinstance(obj, list) or len(obj) > limit:
        raise LessonError(f"{where} must be a list of at most {limit} texts")
    return tuple(t for t in (_text(v, where, each) for v in obj) if t)


def _per_language(obj: Any, where: str, required: bool) -> dict[str, str]:
    if obj is None:
        if required:
            raise LessonError(f"{where} needs text in English or Arabic")
        return {}
    if not isinstance(obj, dict):
        raise LessonError(f"{where} must be a table of languages (en, ar)")
    _check_keys(obj, set(LANGUAGES), where)
    out = {k: _text(v, f"{where}.{k}") for k, v in obj.items()}
    out = {k: v for k, v in out.items() if v}
    if required and not out:
        raise LessonError(f"{where} needs text in English or Arabic")
    return out


def _target(obj: Any, where: str) -> TargetSpec:
    if not isinstance(obj, dict):
        raise LessonError(f"{where} must be a table")
    _check_keys(
        obj,
        {
            "name",
            "control_type",
            "automation_id",
            "containers",
            "nearby_text",
            "image",
            "shown_at_start",
            "sensitive",
        },
        where,
    )
    image = obj.get("image")
    if image is not None and (not isinstance(image, str) or not _IMAGE.fullmatch(image)):
        raise LessonError(f"{where}.image must be a file name like step-1.png")
    shown = obj.get("shown_at_start")
    if shown is not None and not isinstance(shown, bool):
        raise LessonError(f"{where}.shown_at_start must be true or false")
    sensitive = obj.get("sensitive", False)
    if not isinstance(sensitive, bool):
        raise LessonError(f"{where}.sensitive must be true or false")
    return TargetSpec(
        name=_text(obj.get("name"), f"{where}.name", MAX_NAME),
        control_type=_text(obj.get("control_type"), f"{where}.control_type", 40, required=True),
        automation_id=_text(obj.get("automation_id"), f"{where}.automation_id", MAX_NAME),
        containers=_texts(obj.get("containers"), f"{where}.containers"),
        nearby_text=_texts(obj.get("nearby_text"), f"{where}.nearby_text"),
        image=image,
        shown_at_start=shown,
        sensitive=sensitive,
    )


def _step(obj: Any, n: int) -> Step:
    where = f"step {n}"
    if not isinstance(obj, dict):
        raise LessonError(f"{where} must be a table")
    _check_keys(obj, {"action", "say", "target", "keys", "risk"}, where)
    action = obj.get("action")
    if action not in ACTIONS:
        raise LessonError(f"{where}.action must be one of {list(ACTIONS)}")
    target = _target(obj["target"], f"{where}.target") if "target" in obj else None
    if action in NEEDS_TARGET and target is None:
        raise LessonError(f"{where}: a {action} step needs a [steps.target]")
    keys = _text(obj.get("keys"), f"{where}.keys", 40)
    if action == "key" and not _KEYS.fullmatch(keys):
        raise LessonError(f'{where}: a key step needs keys like "Ctrl+S"')
    raw_risk = obj.get("risk") or []
    if not isinstance(raw_risk, list) or any(r not in RISK_KINDS for r in raw_risk):
        raise LessonError(f"{where}.risk must list any of {list(RISK_KINDS)}")
    risk = tuple(k for k in RISK_KINDS if k in raw_risk)
    return Step(
        action=action,
        say=_per_language(obj.get("say"), f"{where}.say", required=True),
        target=target,
        keys=keys,
        risk=risk,
    )


_MODULE = re.compile(r"[a-z][a-z0-9_-]{0,31}")


def _module(value: Any) -> str:
    if value is None or value == "":
        return ""
    if not isinstance(value, str) or not _MODULE.fullmatch(value):
        raise LessonError("app.module must be a short lowercase word, like calc")
    return value


def parse_lesson(data: dict[str, Any], folder: Path | None = None) -> Lesson:
    """Check a parsed ``lesson.toml`` and build the lesson. Raises :class:`LessonError`."""
    _check_keys(
        data,
        {"format", "id", "recorded", "ui_language", "app", "title", "questions", "steps"},
        "lesson",
    )
    if data.get("format") != FORMAT:
        raise LessonError(f"format must be {FORMAT}")
    lesson_id = data.get("id")
    if not isinstance(lesson_id, str) or not _ID.fullmatch(lesson_id):
        raise LessonError("id must be lowercase letters, digits and dashes (at most 64)")
    app = data.get("app")
    if not isinstance(app, dict):
        raise LessonError("[app] is missing")
    _check_keys(app, {"name", "module", "process"}, "app")
    process = _text(app.get("process"), "app.process", 100, required=True)
    questions_raw = data.get("questions") or {}
    if not isinstance(questions_raw, dict):
        raise LessonError("[questions] must be a table of languages (en, ar)")
    _check_keys(questions_raw, set(LANGUAGES), "questions")
    questions = {
        k: _texts(v, f"questions.{k}", MAX_QUESTIONS, MAX_TEXT) for k, v in questions_raw.items()
    }
    raw_steps = data.get("steps")
    if not isinstance(raw_steps, list) or not raw_steps:
        raise LessonError("a lesson needs at least one [[steps]]")
    if len(raw_steps) > MAX_STEPS:
        raise LessonError(f"a lesson has at most {MAX_STEPS} steps")
    recorded = _text(data.get("recorded"), "recorded", 10)
    if recorded and not _DATE.fullmatch(recorded):
        raise LessonError("recorded must be a date like 2026-12-16")
    ui_language = _text(data.get("ui_language"), "ui_language", 10)
    return Lesson(
        id=lesson_id,
        app_name=_text(app.get("name"), "app.name", 100) or process,
        process=process,
        module=_module(app.get("module")),
        title=_per_language(data.get("title"), "title", required=True),
        steps=tuple(_step(s, i + 1) for i, s in enumerate(raw_steps)),
        questions={k: v for k, v in questions.items() if v},
        ui_language=ui_language,
        recorded=recorded,
        folder=folder,
    )


def load_lesson(folder: Path) -> Lesson:
    path = folder / LESSON_FILE
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except OSError as exc:
        raise LessonError(f"{path}: cannot read ({exc.strerror})") from None
    except (tomllib.TOMLDecodeError, UnicodeDecodeError) as exc:
        raise LessonError(f"{path}: not valid TOML ({exc})") from None
    try:
        return parse_lesson(data, folder)
    except LessonError as exc:
        raise LessonError(f"{path}: {exc}") from None


# ----------------------------------------------------------------- writing


def _str(value: str) -> str:
    # A JSON string is a valid TOML basic string.
    return json.dumps(value, ensure_ascii=False)


def _list(values: tuple[str, ...]) -> str:
    return "[" + ", ".join(_str(v) for v in values) + "]"


def to_toml(lesson: Lesson) -> str:
    """Write a lesson as TOML. :func:`parse_lesson` reads it back unchanged."""
    lines = [
        "# iSensei lesson. Steps say what each control is, never where it was on screen.",
        "# Edit the wording freely; see docs/lessons.md for the format.",
        f"format = {FORMAT}",
        f"id = {_str(lesson.id)}",
    ]
    if lesson.recorded:
        lines.append(f"recorded = {_str(lesson.recorded)}")
    if lesson.ui_language:
        lines.append(f"ui_language = {_str(lesson.ui_language)}")
    lines += ["", "[app]", f"name = {_str(lesson.app_name)}"]
    if lesson.module:
        lines.append(f"module = {_str(lesson.module)}")
    lines.append(f"process = {_str(lesson.process)}")
    lines += ["", "[title]"]
    lines += [f"{k} = {_str(v)}" for k, v in lesson.title.items()]
    if lesson.questions:
        lines += ["", "[questions]"]
        lines += [f"{k} = {_list(v)}" for k, v in lesson.questions.items()]
    for step in lesson.steps:
        lines += ["", "[[steps]]", f"action = {_str(step.action)}"]
        if step.keys:
            lines.append(f"keys = {_str(step.keys)}")
        lines += [f"say.{k} = {_str(v)}" for k, v in step.say.items()]
        if step.risk:
            lines.append(f"risk = {_list(step.risk)}")
        t = step.target
        if t is None:
            continue
        lines += [
            "[steps.target]",
            f"name = {_str(t.name)}",
            f"control_type = {_str(t.control_type)}",
        ]
        if t.automation_id:
            lines.append(f"automation_id = {_str(t.automation_id)}")
        if t.containers:
            lines.append(f"containers = {_list(t.containers)}")
        if t.nearby_text:
            lines.append(f"nearby_text = {_list(t.nearby_text)}")
        if t.image:
            lines.append(f"image = {_str(t.image)}")
        if t.shown_at_start is not None:
            lines.append(f"shown_at_start = {'true' if t.shown_at_start else 'false'}")
        if t.sensitive:
            lines.append("sensitive = true")
    return "\n".join(lines) + "\n"
