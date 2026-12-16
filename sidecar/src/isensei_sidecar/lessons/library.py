"""Where lessons live, and loading them.

Lessons are folders under the user's iSensei data folder (``lessons/``), plus any
folders named in ``ISENSEI_LESSONS_DIRS`` (separated like ``PATH``), for example a
shared git repo of company lessons. A folder that fails to load is skipped and its
problem reported; it never stops the others.
"""

from __future__ import annotations

import logging
import os
from dataclasses import dataclass, field
from pathlib import Path

from isensei_sidecar.brain.config import default_config_path
from isensei_sidecar.lessons.format import LESSON_FILE, Lesson, LessonError, load_lesson

log = logging.getLogger(__name__)

DIRS_ENV = "ISENSEI_LESSONS_DIRS"
MAX_LESSONS = 2000


def default_lessons_dir() -> Path:
    """``lessons/`` next to the models config (``%APPDATA%\\iSensei`` on Windows)."""
    return default_config_path().parent / "lessons"


def lesson_dirs() -> list[Path]:
    dirs = [default_lessons_dir()]
    extra = os.environ.get(DIRS_ENV, "")
    dirs += [Path(p) for p in extra.split(os.pathsep) if p.strip()]
    return dirs


@dataclass
class Library:
    """Loads lessons from ``dirs`` and reloads a lesson only when its file changed."""

    dirs: list[Path] = field(default_factory=lesson_dirs)
    _cache: dict[Path, tuple[int, Lesson | LessonError]] = field(default_factory=dict)

    def _folders(self) -> list[Path]:
        out: list[Path] = []
        for d in self.dirs:
            try:
                children = sorted(p for p in d.iterdir() if (p / LESSON_FILE).is_file())
            except OSError:
                continue
            out.extend(children)
        return out[:MAX_LESSONS]

    def scan(self) -> tuple[list[Lesson], list[LessonError]]:
        lessons: list[Lesson] = []
        errors: list[LessonError] = []
        seen: set[str] = set()
        for folder in self._folders():
            try:
                mtime = (folder / LESSON_FILE).stat().st_mtime_ns
            except OSError:
                continue
            cached = self._cache.get(folder)
            if cached is None or cached[0] != mtime:
                try:
                    loaded: Lesson | LessonError = load_lesson(folder)
                except LessonError as exc:
                    log.warning("lesson skipped: %s", exc)
                    loaded = exc
                self._cache[folder] = (mtime, loaded)
            item = self._cache[folder][1]
            if isinstance(item, LessonError):
                errors.append(item)
            elif item.id in seen:
                errors.append(LessonError(f"{folder}: id '{item.id}' is used by another lesson"))
            else:
                seen.add(item.id)
                lessons.append(item)
        return lessons, errors

    def for_app(self, process: str, app: str = "") -> list[Lesson]:
        """Lessons recorded in this app: same process name (case ignored) and, when both
        are known, the same app name. Calc and Writer share ``soffice.bin`` and differ
        only by name."""
        if not process:
            return []
        key = process.casefold()
        return [x for x in self.scan()[0] if x.process.casefold() == key and same_app(x, app)]

    def writable_dir(self) -> Path:
        """Where new recordings are saved."""
        return self.dirs[0]


def same_app(lesson: Lesson, app: str) -> bool:
    """``app`` (from the window in front) names the lesson's app, or either is unknown.
    A lesson whose name is only its process stem (``soffice``) says nothing more."""
    name = lesson.app_name.strip()
    stem = lesson.process.rsplit(".", 1)[0]
    if not app.strip() or not name or name.casefold() == stem.casefold():
        return True
    return " ".join(name.casefold().split()) == " ".join(app.casefold().split())
