"""Recorded lessons: a teacher does a task once, and iSensei answers from it first.

- :mod:`.format`: the lesson file (plain TOML, no screen coordinates).
- :mod:`.library`: where lessons live and loading them.
- :mod:`.match`: which lesson, which step, and which control on the live screen.
- :mod:`.answer`: the answer from a lesson, under the two-model rule.
- :mod:`.record`: turning the teacher's recorded clicks into a lesson.
"""

from isensei_sidecar.lessons.answer import LessonAnswer, Lessons
from isensei_sidecar.lessons.format import Lesson, LessonError, Step, TargetSpec, load_lesson
from isensei_sidecar.lessons.library import Library
from isensei_sidecar.lessons.record import Recorder, RecordError

__all__ = [
    "Lesson",
    "LessonAnswer",
    "LessonError",
    "Lessons",
    "Library",
    "RecordError",
    "Recorder",
    "Step",
    "TargetSpec",
    "load_lesson",
]
