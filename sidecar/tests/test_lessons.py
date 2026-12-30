"""Recorded lessons: the file format, matching, answering under the two-model rule,
and recording. Model replies are recorded; no network, no keys."""

from __future__ import annotations

import asyncio
import base64
import json
import tomllib
from pathlib import Path
from typing import Any

import pytest

from isensei_sidecar.brain.types import ImagePart, TextPart
from isensei_sidecar.lessons import LessonError, Lessons, Library, Recorder, RecordError
from isensei_sidecar.lessons.format import parse_lesson, to_toml
from isensei_sidecar.lessons.match import (
    current_step,
    find_target,
    lesson_request,
    next_step,
    normalize,
    shortlist,
    step_question,
    words,
)
from isensei_sidecar.point import PointRequest
from isensei_sidecar.point.image import decode_png
from isensei_sidecar.point.replay import ReplayBrain
from isensei_sidecar.point.types import Candidate
from tests.point_fixtures import WINDOW, bgra_json, reply, snapshot, window_image

PROCESS = "scalc.exe"
ROLES = ("picker", "checker")

SORT_LESSON = """\
format = 1
id = "sort-ascending"
recorded = "2026-12-16"
ui_language = "en"

[app]
name = "Spreadsheet"
process = "scalc.exe"

[title]
en = "Sort rows from A to Z"
ar = "ترتيب الصفوف من أ إلى ي"

[questions]
en = ["sort my list alphabetically"]
ar = ["كيف أرتب القائمة أبجديًا"]

[[steps]]
action = "click"
say.en = "Open the Sheet menu."
say.ar = "افتح قائمة «ورقة»."
[steps.target]
name = "Sheet"
control_type = "MenuItem"
shown_at_start = true

[[steps]]
action = "click"
say.en = "Choose Sort Ascending."
say.ar = "اختر «فرز تصاعدي»."
[steps.target]
name = "Sort Ascending"
control_type = "MenuItem"
containers = ["Sheet"]
image = "step-2.png"
shown_at_start = false
"""

SAVE_LESSON = """\
format = 1
id = "save-file"

[app]
process = "scalc.exe"

[title]
en = "Save the file"

[[steps]]
action = "key"
keys = "Ctrl+S"
say.en = "Press Ctrl+S."
say.ar = "اضغط Ctrl+S."
"""


def write_lesson(root: Path, text: str, image: bool = False) -> Path:
    data = tomllib.loads(text)
    folder: Path = root / str(data["id"])
    folder.mkdir(parents=True)
    (folder / "lesson.toml").write_text(text, encoding="utf-8")
    if image:
        (folder / "step-2.png").write_bytes(window_image().crop(WINDOW.offset(-100, -50)).to_png())
    return folder


def lesson_reply(lesson: str | None, confidence: str = "high") -> str:
    return json.dumps({"lesson": lesson, "confidence": confidence})


def menu_item(cid: int, name: str, container: str, lang: str = "en") -> dict[str, Any]:
    return {
        "id": cid,
        "source": "uia",
        "control_type": "MenuItem",
        "name": name,
        "containers": [container],
        "rect": {"left": 200, "top": 80, "right": 320, "bottom": 100},
        "enabled": True,
        "actionable": True,
        "masked": False,
        "script": "ar" if lang == "ar" else "latin",
    }


def snap(
    menu_open: bool = False, lang: str = "en", process: str = PROCESS, module: str = ""
) -> dict[str, Any]:
    s = snapshot(lang)
    s["window"]["process"] = process
    if module:
        s["window"]["module"] = module
    if menu_open:
        name = "فرز تصاعدي" if lang == "ar" else "Sort Ascending"
        s["candidates"].append(menu_item(13, name, "ورقة" if lang == "ar" else "Sheet", lang))
    # The fixture's toolbar has a "Sort Ascending" button too; only the menu item fits.
    return s


def ask(
    lessons: Lessons,
    replies: dict[str, list[str]],
    question: str = "How do I sort my list alphabetically?",
    **kw: Any,
) -> tuple[Any, ReplayBrain]:
    brain = ReplayBrain(replies)
    obj: dict[str, Any] = {"question": question, "snapshot": kw.pop("snapshot", snap())}
    if "settings" in kw:
        obj["settings"] = kw.pop("settings")
    req = PointRequest.from_json(obj)
    return asyncio.run(lessons.answer(brain, req)), brain


@pytest.fixture
def lessons(tmp_path: Path) -> Lessons:
    write_lesson(tmp_path, SORT_LESSON, image=True)
    write_lesson(tmp_path, SAVE_LESSON)
    return Lessons(Library([tmp_path]))


# ----------------------------------------------------------------- format


def test_example_lesson_round_trips() -> None:
    lesson = parse_lesson(tomllib.loads(SORT_LESSON))
    assert lesson.id == "sort-ascending" and len(lesson.steps) == 2
    assert lesson.steps[1].target is not None
    assert lesson.steps[1].target.shown_at_start is False
    assert parse_lesson(tomllib.loads(to_toml(lesson))) == lesson


def test_docs_example_is_a_valid_lesson() -> None:
    doc = (Path(__file__).parents[2] / "docs" / "lessons.md").read_text(encoding="utf-8")
    block = doc.split("```toml\n", 1)[1].split("```", 1)[0]
    lesson = parse_lesson(tomllib.loads(block))
    assert lesson.process == "soffice.bin" and len(lesson.steps) == 3


@pytest.mark.parametrize(
    ("change", "problem"),
    [
        (lambda d: d["steps"][0]["target"].update(x=120), "unknown key"),
        (lambda d: d["steps"][0]["target"].update(rect=[1, 2, 3, 4]), "unknown key"),
        (lambda d: d["steps"][0].pop("target"), "needs a [steps.target]"),
        (lambda d: d["steps"][1]["target"].update(image="../secret.png"), "image"),
        (lambda d: d.update(id="Bad Id"), "id must be"),
        (lambda d: d["steps"][0].update(action="drag"), "action"),
        (lambda d: d["steps"][0].update(risk=["explode"]), "risk"),
        (lambda d: d["steps"][0].update(say={}), "needs text"),
        (lambda d: d.update(format=2), "format"),
    ],
)
def test_bad_lessons_are_refused(change: Any, problem: str) -> None:
    data = tomllib.loads(SORT_LESSON)
    change(data)
    with pytest.raises(LessonError, match=problem.replace("[", r"\[")):
        parse_lesson(data)


def test_library_skips_broken_lessons_and_filters_by_app(tmp_path: Path) -> None:
    write_lesson(tmp_path, SORT_LESSON)
    broken = tmp_path / "broken"
    broken.mkdir()
    (broken / "lesson.toml").write_text("format = 1\nid = ", encoding="utf-8")
    lib = Library([tmp_path, tmp_path / "missing"])
    found, errors = lib.scan()
    assert [x.id for x in found] == ["sort-ascending"]
    assert len(errors) == 1 and "not valid TOML" in str(errors[0])
    assert [x.id for x in lib.for_app("SCALC.EXE")] == ["sort-ascending"]
    assert lib.for_app("notepad.exe") == [] and lib.for_app("") == []


# ----------------------------------------------------------------- matching


def test_normalize_unifies_arabic_letters_and_marks() -> None:
    assert normalize("أبجديًا") == normalize("ابجديا")
    assert normalize("الصفحة") == normalize("الصفحه")
    assert words("How do I sort the rows?") == {"sort", "row"}


def test_shortlist_keeps_small_libraries_whole(tmp_path: Path) -> None:
    lessons = [parse_lesson(tomllib.loads(SORT_LESSON))]
    assert shortlist("unrelated words", lessons) == lessons
    many = []
    for i in range(15):
        data = tomllib.loads(SORT_LESSON)
        data["id"] = f"other-{i}"
        data["title"] = {"en": f"Do task number {i}"}
        data["questions"] = {}
        many.append(parse_lesson(data))
    many.append(lessons[0])
    assert shortlist("sort my rows alphabetically", many)[0].id == "sort-ascending"
    assert len(shortlist("task", many)) == 10


def candidates(s: dict[str, Any]) -> tuple[Candidate, ...]:
    return tuple(Candidate.from_json(c) for c in s["candidates"])


def test_find_target_exact_near_absent() -> None:
    lesson = parse_lesson(tomllib.loads(SORT_LESSON))
    sheet, sort_item = (st.target for st in lesson.steps)
    assert sheet is not None and sort_item is not None
    found = find_target(sheet, candidates(snap()))
    assert found.found == "exact" and found.candidate is not None and found.candidate.id == 3
    # The menu item is not open yet; the toolbar button of the same name is not it.
    assert find_target(sort_item, candidates(snap())).found == "absent"
    open_ = find_target(sort_item, candidates(snap(menu_open=True)))
    assert open_.found == "exact" and open_.candidate is not None and open_.candidate.id == 13
    # An Arabic screen: the names differ, so only the models can find it.
    assert find_target(sheet, candidates(snap(lang="ar"))).found == "absent"


def test_current_step_needs_proof_of_progress() -> None:
    lesson = parse_lesson(tomllib.loads(SORT_LESSON))
    assert current_step(lesson, candidates(snap()), None)[0] == 0
    assert current_step(lesson, candidates(snap(menu_open=True)), None)[0] == 1
    # Just pointed at step 1: step 2 comes next once its menu item shows.
    assert current_step(lesson, candidates(snap(menu_open=True)), 0)[0] == 1
    # Menu not open yet: stay on step 1.
    assert current_step(lesson, candidates(snap()), 0)[0] == 0
    # Finished: start over.
    assert current_step(lesson, candidates(snap()), 1)[0] == 0


# ----------------------------------------------------------------- answering


def test_agreed_lesson_still_needs_both_models_to_agree_on_the_control(
    lessons: Lessons,
) -> None:
    d, brain = ask(
        lessons,
        {
            "picker": [lesson_reply("sort-ascending"), reply(3)],
            "checker": [lesson_reply("sort-ascending"), reply(3)],
        },
    )
    assert d.action == "point" and d.reason == "lesson_agreed" and d.target.id == 3
    assert [r.kind for r in d.rounds] == ["lesson", "full"]
    # The pointing question carries the person's question and asks whether the step fits.
    text = "".join(
        p.text for p in brain.requests[1][1].messages[0].parts if isinstance(p, TextPart)
    )
    assert "sort my list alphabetically" in text and "Answer null" in text


def test_models_refusing_the_step_means_words_not_a_point(lessons: Lessons) -> None:
    d, _ = ask(
        lessons,
        {
            "picker": [lesson_reply("sort-ascending"), reply(None)],
            "checker": [lesson_reply("sort-ascending"), reply(None)],
        },
    )
    assert d.action == "none" and d.reason == "lesson_not_on_screen" and d.target is None
    assert d.explanation == "Open the Sheet menu."


def test_exact_match_without_models_only_when_switched_on(lessons: Lessons) -> None:
    d, brain = ask(
        lessons,
        {"picker": [lesson_reply("sort-ascending")], "checker": [lesson_reply("sort-ascending")]},
        settings={"lesson_exact": True},
    )
    assert d.action == "point" and d.reason == "lesson_exact"
    assert d.target.id == 3 and d.target.name == "Sheet"
    assert d.explanation == "Open the Sheet menu."
    assert d.source == "lesson" and not d.best_guess
    assert d.lesson.step == 1 and d.lesson.steps == 2
    assert [r.kind for r in d.rounds] == ["lesson"]
    assert len(brain.requests) == 1 and brain.requests[0][0] == ("picker", "checker")
    out = d.to_json()
    assert out["source"] == "lesson"
    assert out["lesson"] == {
        "id": "sort-ascending",
        "title": "Sort rows from A to Z",
        "step": 1,
        "steps": 2,
    }
    # The lesson list is text only: no screenshot is sent to pick a lesson.
    parts = brain.requests[0][1].messages[0].parts
    assert all(isinstance(p, TextPart) for p in parts)


def test_next_question_moves_to_the_next_step(lessons: Lessons) -> None:
    both = {
        "picker": [
            lesson_reply("sort-ascending"),
            reply(3),
            lesson_reply("sort-ascending"),
            reply(13),
        ],
        "checker": [
            lesson_reply("sort-ascending"),
            reply(3),
            lesson_reply("sort-ascending"),
            reply(13),
        ],
    }
    brain = ReplayBrain(both)
    first = PointRequest.from_json({"question": "sort my list", "snapshot": snap()})
    d1 = asyncio.run(lessons.answer(brain, first))
    assert d1 is not None and d1.lesson is not None and d1.lesson.step == 1
    second = PointRequest.from_json({"question": "sort my list", "snapshot": snap(menu_open=True)})
    d2 = asyncio.run(lessons.answer(brain, second))
    assert d2 is not None and d2.action == "point" and d2.target is not None
    assert d2.target.id == 13 and d2.lesson is not None and d2.lesson.step == 2


def test_answer_in_arabic_uses_the_arabic_step(lessons: Lessons) -> None:
    d, _ = ask(
        lessons,
        {
            "picker": [lesson_reply("sort-ascending"), reply(3)],
            "checker": [lesson_reply("sort-ascending"), reply(3)],
        },
        question="كيف أرتب القائمة أبجديًا؟",
    )
    assert d.language == "ar" and d.explanation == "افتح قائمة «ورقة»."
    assert d.lesson.title == "ترتيب الصفوف من أ إلى ي"


def step_reply(step: int | None, confidence: str = "high") -> str:
    return json.dumps({"step": step, "confidence": confidence})


def test_app_in_another_language_asks_both_models_for_the_step(lessons: Lessons) -> None:
    # An English lesson, the Arabic app with its menu open: no name matches.
    d, brain = ask(
        lessons,
        {r: [lesson_reply("sort-ascending"), step_reply(2), reply(13)] for r in ROLES},
        snapshot=snap(menu_open=True, lang="ar"),
    )
    assert d.action == "point" and d.target.id == 13 and d.lesson.step == 2
    assert [r.kind for r in d.rounds] == ["lesson", "lesson_step", "full"]
    assert [p.lesson_step for p in d.rounds[1].picks] == [2, 2]
    asked = brain.requests[1][1].messages[0].parts
    assert len(asked) == 1 and isinstance(asked[0], TextPart)  # text only, no picture
    assert "فرز تصاعدي" in asked[0].text and "Sort Ascending" in asked[0].text
    assert '"left"' not in asked[0].text


@pytest.mark.parametrize(
    ("picker", "checker"),
    [
        (step_reply(2), step_reply(1)),
        (step_reply(2), step_reply(None)),
        (step_reply(2), step_reply(2, "low")),
        (step_reply(2), step_reply(9)),
        (step_reply(2), "!timeout"),
        ("not json", step_reply(2)),
        (step_reply(None), step_reply(None)),
    ],
)
def test_no_agreement_on_the_step_keeps_the_local_one(
    lessons: Lessons, picker: str, checker: str
) -> None:
    d, _ = ask(
        lessons,
        {
            "picker": [lesson_reply("sort-ascending"), picker, reply(None)],
            "checker": [lesson_reply("sort-ascending"), checker, reply(None)],
        },
        snapshot=snap(menu_open=True, lang="ar"),
    )
    assert d.action == "none" and d.lesson.step == 1


def test_agreed_step_still_needs_both_models_to_agree_on_the_control(lessons: Lessons) -> None:
    d, _ = ask(
        lessons,
        {
            "picker": [lesson_reply("sort-ascending"), step_reply(2), reply(13)],
            "checker": [lesson_reply("sort-ascending"), step_reply(2), reply(None), reply(None)],
        },
        snapshot=snap(menu_open=True, lang="ar"),
    )
    assert d.action != "point"


@pytest.mark.parametrize("menu_open", [False, True])
def test_app_in_the_lesson_language_is_not_asked_for_the_step(
    lessons: Lessons, menu_open: bool
) -> None:
    d, _ = ask(
        lessons,
        {r: [lesson_reply("sort-ascending"), reply(13 if menu_open else 3)] for r in ROLES},
        snapshot=snap(menu_open=menu_open),
    )
    assert d.action == "point" and [r.kind for r in d.rounds] == ["lesson", "full"]


@pytest.mark.parametrize(
    "replies",
    [
        {"picker": [lesson_reply("sort-ascending")], "checker": [lesson_reply(None)]},
        {"picker": [lesson_reply("sort-ascending")], "checker": [lesson_reply("save-file")]},
        {
            "picker": [lesson_reply("sort-ascending", "low")],
            "checker": [lesson_reply("sort-ascending")],
        },
        {"picker": [lesson_reply("made-up")], "checker": [lesson_reply("made-up")]},
        {"picker": ["not json"], "checker": [lesson_reply("sort-ascending")]},
    ],
)
def test_no_agreement_means_no_lesson(lessons: Lessons, replies: dict[str, list[str]]) -> None:
    d, _ = ask(lessons, replies)
    assert d is None


def test_checker_failure_never_answers_from_one_model(lessons: Lessons) -> None:
    d, _ = ask(lessons, {"picker": [lesson_reply("sort-ascending")], "checker": ["!no_credit"]})
    assert d.action == "not_sure" and d.reason == "checker_failed" and d.target is None
    # No lesson picked by the picker either: let the normal path report the checker.
    d, _ = ask(lessons, {"picker": [lesson_reply(None)], "checker": ["!no_credit"]})
    assert d is None


def test_picker_failure_is_an_error(lessons: Lessons) -> None:
    d, _ = ask(lessons, {"picker": ["!auth"], "checker": [lesson_reply("sort-ascending")]})
    assert d.action == "error" and d.reason == "picker_auth"


def test_no_lesson_answer_from_one_model(tmp_path: Path) -> None:
    write_lesson(tmp_path, SORT_LESSON)
    lessons = Lessons(Library([tmp_path]))
    d, brain = ask(lessons, {"picker": [lesson_reply("sort-ascending", "high")]})
    assert d is None and brain.requests == []


def test_other_apps_and_unreadable_windows_skip_lessons(lessons: Lessons) -> None:
    d, brain = ask(lessons, {"picker": [], "checker": []}, snapshot=snap(process="notepad.exe"))
    assert d is None and brain.requests == []
    s = snap()
    s["status"] = "private"
    d, brain = ask(lessons, {"picker": [], "checker": []}, snapshot=s)
    assert d is None and brain.requests == []


def test_near_match_asks_both_models_with_the_step_picture(lessons: Lessons) -> None:
    # Arabic app: "Sheet" is not found by name, so the models must find it.
    lessons.remember("sort-ascending", 0)  # step 1 was just shown: now step 2
    s = snap(menu_open=True, lang="ar")
    d, brain = ask(
        lessons,
        {
            "picker": [
                lesson_reply("sort-ascending"),
                step_reply(2),
                reply(13, "اختر فرز تصاعدي."),
            ],
            "checker": [lesson_reply("sort-ascending"), step_reply(2), reply(13)],
        },
        question="كيف أرتب القائمة أبجديًا؟",
        snapshot=s,
    )
    assert d.action == "point" and d.reason == "lesson_agreed" and d.target.id == 13
    assert d.explanation == "اختر «فرز تصاعدي»."  # the lesson's words, not the model's
    assert [r.kind for r in d.rounds] == ["lesson", "lesson_step", "full"]
    asked = brain.requests[1][1].messages[0].parts[0]
    assert isinstance(asked, TextPart) and "Step 1 was shown" in asked.text
    parts = brain.requests[2][1].messages[0].parts
    images = [p for p in parts if isinstance(p, ImagePart)]
    assert len(images) == 2  # the screen, then the step's small picture
    text = "".join(p.text for p in parts if isinstance(p, TextPart))
    assert "Sort Ascending" in text and "recorded lesson" in text


def test_near_match_disagreement_does_not_point(lessons: Lessons) -> None:
    lessons.remember("sort-ascending", 0)
    d, _ = ask(
        lessons,
        {
            "picker": [lesson_reply("sort-ascending"), step_reply(2), reply(13), reply(13)],
            "checker": [lesson_reply("sort-ascending"), step_reply(2), reply(10), reply(10)],
        },
        snapshot=snap(menu_open=True, lang="ar"),
    )
    assert d.action == "not_sure" and d.target is None
    assert d.explanation == "Choose Sort Ascending." and d.source == "lesson"


def test_control_not_on_screen_says_the_step_in_words(lessons: Lessons) -> None:
    d, _ = ask(
        lessons,
        {
            "picker": [lesson_reply("sort-ascending"), step_reply(1), reply(None)],
            "checker": [lesson_reply("sort-ascending"), step_reply(1), reply(None)],
        },
        snapshot=snap(lang="ar"),
    )
    assert d.action == "none" and d.reason == "lesson_not_on_screen"
    assert d.explanation == "Open the Sheet menu." and d.lesson.step == 1


def test_key_step_answers_in_words(lessons: Lessons) -> None:
    d, _ = ask(
        lessons,
        {"picker": [lesson_reply("save-file")], "checker": [lesson_reply("save-file")]},
        question="how do I save",
    )
    assert d.action == "none" and d.reason == "lesson_say" and d.explanation == "Press Ctrl+S."


def test_risky_step_is_flagged(tmp_path: Path) -> None:
    text = SORT_LESSON.replace('name = "Sheet"', 'name = "Delete Rows"').replace(
        'control_type = "MenuItem"\nshown_at_start = true',
        'control_type = "Button"\nshown_at_start = true',
        1,
    )
    write_lesson(tmp_path, text)
    lessons = Lessons(Library([tmp_path]))
    d, _ = ask(
        lessons,
        {
            "picker": [lesson_reply("sort-ascending"), reply(10)],
            "checker": [lesson_reply("sort-ascending"), reply(10)],
        },
    )
    assert d.action == "point" and d.target.control_type == "Button"
    assert d.risk == ("delete",)


def test_lessons_from_another_app_on_the_same_process_are_skipped(tmp_path: Path) -> None:
    text = SORT_LESSON.replace('process = "scalc.exe"', 'module = "calc"\nprocess = "scalc.exe"')
    write_lesson(tmp_path, text)
    lessons = Lessons(Library([tmp_path]))
    for module in ("writer", ""):
        d, brain = ask(lessons, {"picker": [], "checker": []}, snapshot=snap(module=module))
        assert d is None and brain.requests == []
    assert Library([tmp_path]).for_app(PROCESS, "calc")
    # Saved and read back with its module.
    lesson = Library([tmp_path]).for_app(PROCESS, "calc")[0]
    assert 'module = "calc"' in to_toml(lesson)


def test_lesson_pick_names_the_app_in_front() -> None:
    lesson = parse_lesson(tomllib.loads(SORT_LESSON))
    req = lesson_request("sort", [lesson], "Spreadsheet")
    text = req.messages[0].parts[0].text  # type: ignore[union-attr]
    assert "App in front: Spreadsheet" in text and '"app": "Spreadsheet"' in text
    # The role's own output limit applies: thinking counts against it, so a short cap
    # of its own cut the checker's reply off mid-JSON.
    assert req.max_tokens is None


def test_step_question_asks_whether_the_step_fits() -> None:
    lesson = parse_lesson(tomllib.loads(SORT_LESSON))
    q = step_question(lesson, 1, "sort my list", "en")
    assert "step 2 of 2" in q and "Open the Sheet menu." in q and "another tab" in q


def test_linked_step_picture_is_refused(tmp_path: Path) -> None:
    folder = write_lesson(tmp_path, SORT_LESSON)
    outside = tmp_path / "elsewhere.png"
    outside.write_bytes(window_image().to_png())
    (folder / "step-2.png").symlink_to(outside)
    lesson = Library([tmp_path]).for_app(PROCESS)[0]
    assert lesson.image_path(lesson.steps[1]) is None


def test_progress_is_forgotten_after_ten_minutes(tmp_path: Path) -> None:
    now = [1000.0]
    lessons = Lessons(Library([tmp_path]), clock=lambda: now[0])
    lessons.remember("x", 1)
    assert lessons.last_step("x") == 1
    now[0] += 601
    assert lessons.last_step("x") is None


# ----------------------------------------------------------------- recording


def start(rec: Recorder, **kw: Any) -> None:
    rec.start(
        {
            "title": kw.get("title", "Sort rows from A to Z"),
            "language": kw.get("language", "en"),
            "app": {"name": "Spreadsheet", "process": PROCESS},
            "ui_language": "en",
            "candidates": snapshot()["candidates"],
        }
    )


def step_params(name: str, control_type: str = "MenuItem", **kw: Any) -> dict[str, Any]:
    target = {"name": name, "control_type": control_type, "containers": kw.pop("containers", [])}
    target.update(kw.pop("target", {}))
    return {
        "action": kw.pop("action", "click"),
        "target": target,
        "image": bgra_json(window_image()),
        "window_rect": WINDOW.to_json(),
        "target_rect": kw.pop("rect", {"left": 192, "top": 154, "right": 240, "bottom": 174}),
        **kw,
    }


def wording_reply(n: int) -> str:
    return json.dumps(
        {
            "title": {"en": "Sort rows from A to Z", "ar": "ترتيب الصفوف من أ إلى ي"},
            "questions": {"en": ["sort alphabetically"], "ar": ["كيف أرتب أبجديًا"]},
            "steps": [
                {"en": f"Step {i + 1} in English.", "ar": f"الخطوة {i + 1} بالعربي."}
                for i in range(n)
            ],
        },
        ensure_ascii=False,
    )


def test_record_and_save_a_lesson(tmp_path: Path) -> None:
    rec = Recorder()
    start(rec)
    rec.add(step_params("Sheet"))
    rec.add(step_params("Sort Ascending", containers=["Sheet"]))
    rec.add({"action": "key", "keys": "Ctrl+S"})
    brain = ReplayBrain({"picker": [wording_reply(3)]})
    out = asyncio.run(rec.finish(brain, "picker", tmp_path))
    assert out["id"] == "sort-rows-from-a-to-z" and out["steps"] == 3 and out["drafted"]
    folder = Path(out["folder"])
    text = (folder / "lesson.toml").read_text(encoding="utf-8")
    lesson = parse_lesson(tomllib.loads(text), folder)
    assert lesson.title["ar"] == "ترتيب الصفوف من أ إلى ي"
    assert lesson.steps[0].say == {"en": "Step 1 in English.", "ar": "الخطوة 1 بالعربي."}
    t0, t1 = lesson.steps[0].target, lesson.steps[1].target
    assert t0 is not None and t1 is not None
    # "Sheet" was on screen at the start; the menu's "Sort Ascending" item was not
    # (the toolbar button of the same name is a different control).
    assert t0.shown_at_start is True and t1.shown_at_start is False
    assert lesson.steps[2].keys == "Ctrl+S" and lesson.steps[2].target is None
    # Small pictures, and no coordinates anywhere in the file.
    png = decode_png((folder / "step-1.png").read_bytes())
    assert png.width <= 360 and png.height <= 160
    for word in ("rect", "left", "top", "192", "154"):
        assert word not in text
    assert rec.current is None
    # It loads as a lesson right away, and a second recording gets its own folder.
    assert [x.id for x in Library([tmp_path]).for_app(PROCESS)] == ["sort-rows-from-a-to-z"]
    start(rec)
    rec.add(step_params("Sheet"))
    again = asyncio.run(rec.finish(None, "picker", tmp_path, draft=False))
    assert again["id"] == "sort-rows-from-a-to-z-2"


def test_typed_text_is_never_kept_and_typing_is_one_step(tmp_path: Path) -> None:
    rec = Recorder()
    start(rec)
    field_ = {"target": {"automation_id": "name-box"}}
    rec.add(step_params("Name Box", "ComboBox", action="type", text="my secret", **field_))
    rec.add(step_params("Name Box", "ComboBox", action="type", text="more", **field_))
    assert len(rec.current.steps) == 1  # type: ignore[union-attr]
    out = asyncio.run(rec.finish(None, "picker", tmp_path, draft=False))
    text = (Path(out["folder"]) / "lesson.toml").read_text(encoding="utf-8")
    assert "secret" not in text and "more" not in text
    assert 'say.en = "Type in \\"Name Box\\"."' in text
    assert 'say.ar = "اكتب في «Name Box»."' in text


def test_hidden_fields_are_painted_over(tmp_path: Path) -> None:
    rec = Recorder()
    start(rec)
    rect = {"left": 140, "top": 82, "right": 300, "bottom": 100}
    rec.add(step_params("Password", "Edit", rect=rect, target={"masked": True}))
    png = rec.current.steps[0].png  # type: ignore[union-attr]
    assert png is not None
    img = decode_png(png)
    # The middle of the control is solid grey.
    mid = (img.height // 2 * img.width + img.width // 2) * 4
    assert tuple(img.rgba[mid : mid + 3]) == (128, 128, 128)


def test_wording_falls_back_to_templates(tmp_path: Path) -> None:
    rec = Recorder()
    start(rec, title="ترتيب الصفوف", language="ar")
    rec.add(step_params("Sheet"))
    brain = ReplayBrain({"picker": ["!timeout"]})
    out = asyncio.run(rec.finish(brain, "picker", tmp_path))
    assert not out["drafted"] and out["id"].startswith("lesson-")
    lesson = parse_lesson(tomllib.loads((Path(out["folder"]) / "lesson.toml").read_text("utf-8")))
    assert lesson.steps[0].say == {"en": 'Click "Sheet".', "ar": "اضغط على «Sheet»."}
    assert lesson.title == {"ar": "ترتيب الصفوف"}


def test_quitting_while_the_wording_is_written_keeps_the_lesson(tmp_path: Path) -> None:
    class Slow(ReplayBrain):
        async def ask_roles(self, roles: Any, request: Any) -> Any:
            await asyncio.sleep(30)

    rec = Recorder()
    start(rec)
    rec.add(step_params("Sheet"))

    async def quit_soon() -> None:
        async with asyncio.timeout(0.05):
            await rec.finish(Slow({"picker": []}), "picker", tmp_path)

    with pytest.raises(TimeoutError):
        asyncio.run(quit_soon())
    (lesson,) = Library([tmp_path]).for_app(PROCESS)
    assert lesson.steps[0].say["en"] == 'Click "Sheet".'


def test_recording_mistakes_are_refused(tmp_path: Path) -> None:
    rec = Recorder()
    with pytest.raises(RecordError, match="not recording"):
        rec.add(step_params("Sheet"))
    start(rec)
    with pytest.raises(RecordError, match="needs a 'target'"):
        rec.add({"action": "click"})
    with pytest.raises(RecordError, match="keys"):
        rec.add({"action": "key", "keys": "<script>"})
    with pytest.raises(RecordError, match="nothing was recorded"):
        asyncio.run(rec.finish(None, "picker", tmp_path))
    rec.cancel()
    assert rec.current is None and not any(tmp_path.iterdir())


def test_bad_wording_reply_is_ignored(tmp_path: Path) -> None:
    rec = Recorder()
    start(rec)
    rec.add(step_params("Sheet"))
    brain = ReplayBrain({"picker": [wording_reply(5)]})  # wrong number of steps
    out = asyncio.run(rec.finish(brain, "picker", tmp_path))
    assert not out["drafted"]


def test_step_picture_has_no_more_than_the_control_and_a_margin() -> None:
    rec = Recorder()
    start(rec)
    rec.add(step_params("Sheet"))
    png = rec.current.steps[0].png  # type: ignore[union-attr]
    assert png is not None
    img = decode_png(base64.b64decode(base64.b64encode(png)))
    assert (img.width, img.height) == (48 + 24, 20 + 24)


def test_double_click_replaces_its_first_click() -> None:
    rec = Recorder()
    start(rec)
    rec.add(step_params("Sheet"))
    rec.add(step_params("Sheet", action="double_click"))
    assert [s.action for s in rec.current.steps] == ["double_click"]  # type: ignore[union-attr]


def _with_third_step(third_in: list[str], step2_in: list[str]) -> Any:
    """The sort lesson plus a third step on the toolbar's Underline button."""
    data = tomllib.loads(SORT_LESSON)
    data["steps"][1]["target"]["containers"] = step2_in
    target = {"name": "Underline", "control_type": "Button", "shown_at_start": False}
    if third_in:
        target["containers"] = third_in
    data["steps"].append({"action": "click", "say": {"en": "Third."}, "target": target})
    return parse_lesson(data)


def _screen_with_underline_in(container: list[str]) -> tuple[Candidate, ...]:
    s = snap(menu_open=True)
    s["candidates"][-1]["containers"] = []
    for c in s["candidates"]:
        if c["name"] == "Underline":
            c["containers"] = container
    return candidates(s)


def _dialog_screen(with_step2: bool) -> tuple[Candidate, ...]:
    s = snap(menu_open=True)
    s["candidates"][-1]["containers"] = ["Options", "Sort"]
    if not with_step2:
        s["candidates"].pop()  # step 2's control is on another tab
    for c in s["candidates"]:
        if c["name"] == "Underline":
            c["containers"] = ["Sort"]
    return candidates(s)


def test_current_step_in_a_dialog_is_the_first_step_on_it() -> None:
    # Steps 2 and 3 show at once, like a radio button and its dialog's next control.
    lesson = _with_third_step(["Sort"], ["Options", "Sort"])
    assert current_step(lesson, _dialog_screen(with_step2=True), None)[0] == 1
    # Step 2's control is not shown: step 3 is proposed, and the models are told the
    # step before it so they can refuse when it clearly has not been done.
    assert current_step(lesson, _dialog_screen(with_step2=False), None)[0] == 2


def test_a_generic_button_proves_nothing() -> None:
    data = tomllib.loads(SORT_LESSON)
    data["steps"].append(
        {
            "action": "click",
            "say": {"en": "Click OK."},
            "target": {
                "name": "OK",
                "control_type": "Button",
                "containers": ["Other dialog"],
                "shown_at_start": False,
            },
        }
    )
    lesson = parse_lesson(data)
    s = snap()
    # The lesson's OK sat in "Other dialog"; an OK with no group says nothing about which
    # dialog is open, so it does not jump to the last step.
    s["candidates"].append({**menu_item(40, "OK", "Other dialog"), "control_type": "Button"})
    s["candidates"][-1]["containers"] = []
    assert current_step(lesson, candidates(s), None)[0] == 0


def test_current_step_in_a_submenu_is_the_revealed_item() -> None:
    # Step 3's control sits inside step 2's (a submenu it opened): step 3 it is.
    lesson = _with_third_step(["Sort Ascending"], [])
    screen = _screen_with_underline_in(["Sort Ascending"])
    assert current_step(lesson, screen, None)[0] == 2


def _hide_columns() -> Any:
    def step(name: str, containers: list[str], start: bool) -> dict[str, Any]:
        target = {"name": name, "control_type": "MenuItem", "containers": containers}
        return {
            "action": "click",
            "say": {"en": f"Choose {name}."},
            "target": {**target, "shown_at_start": start},
        }

    data = tomllib.loads(SORT_LESSON)
    data["steps"] = [
        step("Format", [], True),
        step("Columns", ["Format"], False),
        step("Hide", ["Columns", "Format"], False),
    ]
    return parse_lesson(data)


def _open_menus(*names: str) -> tuple[Candidate, ...]:
    # An open menu's entries come without the name of their menu.
    entries = [{**menu_item(50 + i, n, ""), "containers": []} for i, n in enumerate(names)]
    return tuple(Candidate.from_json(c) for c in entries)


def test_an_entry_of_an_open_top_menu_moves_the_lesson_on() -> None:
    screen = _open_menus("Format", "Rows", "Columns")
    assert current_step(_hide_columns(), screen, None)[0] == 1
    assert current_step(_hide_columns(), screen, 0)[0] == 1


@pytest.mark.parametrize("last", [None, 0, 1])
def test_the_same_entry_in_another_submenu_proves_nothing(last: int | None) -> None:
    # Format > Rows is open. Its "Hide" would hide the row, not the column.
    screen = _open_menus("Format", "Rows", "Columns", "Height...", "Hide", "Show")
    lesson = _hide_columns()
    assert current_step(lesson, screen, last)[0] == 1
    assert next_step(lesson, screen, 1)[0] == 1
    # Not even when the entry that opens the right submenu isn't listed.
    assert current_step(lesson, _open_menus("Format", "Hide"), last)[0] < 2
    assert next_step(lesson, _open_menus("Format", "Hide"), 1)[0] == 1


def test_models_agreeing_on_another_kind_of_control_is_not_a_lesson_point(
    lessons: Lessons,
) -> None:
    # Step 1 is the Sheet menu item; both models agree on a toolbar button instead.
    d, _ = ask(
        lessons,
        {
            "picker": [lesson_reply("sort-ascending"), reply(10)],
            "checker": [lesson_reply("sort-ascending"), reply(10)],
        },
    )
    assert d.action == "none" and d.reason == "lesson_other_control" and d.target is None
    assert d.explanation == "Open the Sheet menu." and d.source == "lesson"
