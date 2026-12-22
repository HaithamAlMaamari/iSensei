"""The agreement rule, played with recorded model replies."""

from __future__ import annotations

import asyncio
import base64
import json
from typing import Any

import pytest

from isensei_sidecar.brain.types import ImagePart, TextPart
from isensei_sidecar.point import Decision, PointRequest, decide
from isensei_sidecar.point.image import decode_png
from isensei_sidecar.point.replay import ReplayBrain
from tests.point_fixtures import WINDOW, reply, snapshot


def run(
    replies: dict[str, list[str]],
    question: str = "How do I make this text bold?",
    lang: str = "en",
    **req: Any,
) -> tuple[Decision, ReplayBrain]:
    brain = ReplayBrain(replies)
    snap = req.pop("snap", None) or snapshot(lang)
    request = PointRequest.from_json({"question": question, "snapshot": snap, **req})
    return asyncio.run(decide(brain, request)), brain


def image_of(brain: ReplayBrain, call: int) -> tuple[int, int]:
    _roles, request = brain.requests[call]
    img = next(p for p in request.messages[0].parts if isinstance(p, ImagePart))
    bmp = decode_png(base64.b64decode(img.data))
    return bmp.width, bmp.height


def text_of(brain: ReplayBrain, call: int) -> str:
    _roles, request = brain.requests[call]
    return "".join(p.text for p in request.messages[0].parts if isinstance(p, TextPart))


def test_both_agree_points_in_one_round() -> None:
    d, brain = run({"picker": [reply(7)], "checker": [reply(7, "Press Bold.")]})
    assert d.action == "point" and d.reason == "agreed"
    assert d.target is not None and d.target.id == 7 and d.target.name == "Bold"
    assert d.target.rect.left == WINDOW.left + 260
    assert d.explanation == "Click Bold."
    assert d.risk == () and d.best_guess and not d.less_sure
    assert len(d.rounds) == 1 and brain.requests[0][0] == ("picker", "checker")
    assert image_of(brain, 0) == (WINDOW.width, WINDOW.height)


def test_both_none_does_not_point() -> None:
    d, _ = run(
        {"picker": [reply(None, "There is no chart here.")], "checker": [reply(None, "No.")]},
        question="Where is the pivot chart?",
    )
    assert d.action == "none" and d.target is None
    assert d.explanation == "There is no chart here."


def test_disagree_then_agree_in_the_runoff() -> None:
    d, brain = run(
        {
            "picker": [reply(7), reply(7, "Use the Bold button.")],
            "checker": [reply(8), reply(7)],
        }
    )
    assert d.action == "point" and d.reason == "agreed_after_runoff"
    assert d.target is not None and d.target.id == 7
    assert [r.kind for r in d.rounds] == ["full", "runoff"]
    assert d.explanation == "Use the Bold button."
    # The runoff shows only the two proposed boxes, close up, and says so.
    assert d.rounds[1].candidate_ids == (7, 8)
    assert brain.requests[1][0] == ("picker", "checker")
    text = text_of(brain, 1)
    assert "proposed for this question: 7 and 8" in text
    assert '"box": 9' not in text
    zw, zh = image_of(brain, 1)
    assert zw > 300 and zh > 300  # enlarged crop of a small region


def test_runoff_agreement_on_a_confident_proposal_points_at_any_runoff_confidence() -> None:
    # Recorded on the PC (main.ar.007): the picker had no pick, the checker proposed
    # Font Size with high confidence, and the picker then agreed with medium.
    d, _ = run(
        {
            "picker": [reply(None, confidence="medium"), reply(7, confidence="medium")],
            "checker": [reply(7), reply(7)],
        }
    )
    assert d.action == "point" and d.reason == "agreed_after_runoff"


def test_runoff_cannot_settle_on_a_shaky_first_proposal() -> None:
    # The picker proposed 7 with medium confidence; the checker then agrees to it.
    d, _ = run(
        {"picker": [reply(7, confidence="medium"), reply(7)], "checker": [reply(8), reply(7)]}
    )
    assert d.action == "not_sure" and d.reason == "disagree"
    # The checker's confident proposal can win if the picker comes round to it.
    d, _ = run(
        {"picker": [reply(7, confidence="medium"), reply(8)], "checker": [reply(8), reply(8)]}
    )
    assert d.action == "point" and d.target is not None and d.target.id == 8


def test_a_last_look_with_the_reasons_can_settle_a_disagreement() -> None:
    # Writer's "Make the top margin 3 cm": the picker keeps the right button with medium
    # confidence, the checker first proposed a list that doesn't offer 3 cm.
    first = [reply(7, "Opens every margin.", confidence="medium"), reply(7, confidence="medium")]
    d, brain = run(
        {
            "picker": [*first, reply(7, "Press Bold.")],
            "checker": [reply(8, "Pick a margin."), reply(7), reply(7)],
        }
    )
    assert d.action == "point" and d.reason == "agreed_after_reasons"
    assert d.target is not None and d.target.id == 7 and d.explanation == "Press Bold."
    assert [r.kind for r in d.rounds] == ["full", "runoff", "weigh"]
    text = text_of(brain, 2)
    assert '{"box": 7, "reason": "Opens every margin."}' in text
    assert '{"box": 8, "reason": "Pick a margin."}' in text
    assert '"box": 9' in text  # the whole window again, not only the proposed boxes
    # Anything short of both being sure of the same box stays "not sure".
    for p3, c3 in (
        (reply(7, confidence="medium"), reply(7)),
        (reply(7), reply(7, confidence="medium")),
        (reply(7), reply(8)),
        (reply(7), reply(None)),
        (reply(9), reply(9)),  # neither was proposed
    ):
        d, _ = run({"picker": [*first, p3], "checker": [reply(8), reply(7), c3]})
        assert d.action == "not_sure" and d.reason == "disagree"


def test_no_last_look_for_a_picker_that_guessed_or_changed_its_mind() -> None:
    for picker in (
        [reply(7, confidence="low"), reply(7)],
        [reply(7, confidence="medium"), reply(None)],
        [reply(None), reply(8, confidence="medium")],
    ):
        d, _ = run({"picker": picker, "checker": [reply(8, confidence="medium"), reply(None)]})
        assert d.action == "not_sure" and len(d.rounds) == 2


def test_no_last_look_when_only_one_box_was_proposed() -> None:
    d, _ = run(
        {
            "picker": [reply(7, confidence="medium"), reply(7)],
            "checker": [reply(None, "It isn't here."), reply(None)],
        }
    )
    assert d.action == "not_sure" and [r.kind for r in d.rounds] == ["full", "runoff"]


def test_same_action_twins_point_when_both_endorse_the_box() -> None:
    # Each keeps its own box in the runoff, but both say the other also works.
    d, _ = run(
        {
            "picker": [reply(7, confidence="medium"), reply(7, also_ok=[8])],
            "checker": [reply(8), reply(8, also_ok=[7])],
        }
    )
    # 7 was only proposed with medium confidence, so the checker's 8 is the one.
    assert d.action == "point" and d.reason == "agreed_same_action"
    assert d.target is not None and d.target.id == 8
    d, _ = run(
        {"picker": [reply(7), reply(7, also_ok=[8])], "checker": [reply(8), reply(8, also_ok=[7])]}
    )
    assert d.target is not None and d.target.id == 7  # the picker's box first


def test_same_action_needs_both_to_endorse_a_confident_proposal() -> None:
    # The picker says the checker's box also works: both now back 8.
    d, _ = run({"picker": [reply(7), reply(7, also_ok=[8])], "checker": [reply(8), reply(8)]})
    assert d.action == "point" and d.target is not None and d.target.id == 8
    # Neither backs the other's box.
    d, _ = run({"picker": [reply(7), reply(7)], "checker": [reply(8), reply(8)]})
    assert d.action == "not_sure"
    # Both endorse 7, but 7 came only from a medium-confidence first pick.
    d, _ = run(
        {
            "picker": [reply(7, confidence="medium"), reply(7)],
            "checker": [reply(8, confidence="medium"), reply(8, also_ok=[7])],
        }
    )
    assert d.action == "not_sure"


def test_also_ok_is_cleaned() -> None:
    from isensei_sidecar.point.prompt import parse_reply

    r = parse_reply('{"box": 7, "also_ok": [7, 8, 8, 99, true, "9"]}', {7, 8, 9})
    assert r["also_ok"] == (8,)
    assert parse_reply('{"box": 7}', {7})["also_ok"] == ()


def test_runoff_answer_outside_the_proposals_is_unusable() -> None:
    d, _ = run({"picker": [reply(7), reply(9)], "checker": [reply(8), reply(9)]})
    assert d.action == "not_sure"
    assert d.rounds[1].picks[0].error == "bad_reply"


def test_disagree_twice_says_not_sure_and_names_both() -> None:
    d, _ = run({"picker": [reply(7), reply(7)], "checker": [reply(8), reply(8)]})
    assert d.action == "not_sure" and d.target is None and d.reason == "disagree"
    assert [a["name"] for a in d.alternatives] == ["Bold", "Italic"]


def _with_size_edit() -> dict[str, Any]:
    snap = snapshot()
    combo = snap["candidates"][5]  # 6: Font Size combo box
    r = combo["rect"]
    edit = dict(
        combo,
        id=13,
        control_type="Edit",
        rect={
            "left": r["left"] + 2,
            "top": r["top"] + 2,
            "right": r["right"] - 14,
            "bottom": r["bottom"] - 2,
        },
    )
    snap["candidates"].append(edit)
    return snap


def test_combo_box_and_its_edit_count_as_one_control() -> None:
    d, brain = run(
        {"picker": [reply(6)], "checker": [reply(13)]},
        question="How do I make the text bigger?",
        snap=_with_size_edit(),
    )
    assert d.action == "point" and d.reason == "agreed_same_control"
    assert d.target is not None and d.target.id == 6  # the picker's mark
    assert len(brain.requests) == 1


def test_different_controls_with_one_name_or_a_container_are_not_merged() -> None:
    snap = snapshot()
    # A toolbar named like the button inside it is still not the same control.
    snap["candidates"].append(
        {
            "id": 20,
            "control_type": "ToolBar",
            "name": "Bold",
            "rect": {"left": 350, "top": 80, "right": 520, "bottom": 108},
        }
    )
    d, _ = run({"picker": [reply(7), reply(7)], "checker": [reply(20), reply(20)]}, snap=snap)
    assert d.action == "not_sure"
    # Same name side by side (not nested) is not merged either.
    snap = snapshot()
    snap["candidates"][7]["name"] = "Bold"  # 8 sits next to 7
    d, _ = run({"picker": [reply(7), reply(7)], "checker": [reply(8), reply(8)]}, snap=snap)
    assert d.action == "not_sure"


def test_one_none_one_box_goes_to_a_single_proposal_runoff() -> None:
    d, brain = run({"picker": [reply(None), reply(None)], "checker": [reply(11), reply(11)]})
    assert d.action == "not_sure"
    assert [a["id"] for a in d.alternatives] == [11]
    assert "Box 11 was proposed" in text_of(brain, 1)
    d, _ = run({"picker": [reply(None), reply(11)], "checker": [reply(11), reply(11)]})
    assert d.action == "point" and d.reason == "agreed_after_runoff"
    d, _ = run(
        {"picker": [reply(None), reply(11)], "checker": [reply(11, confidence="medium"), reply(11)]}
    )
    assert d.action == "not_sure"


def test_zoom_off_refuses_on_disagreement_without_a_second_round() -> None:
    d, brain = run({"picker": [reply(7)], "checker": [reply(8)]}, settings={"zoom": False})
    assert d.action == "not_sure" and len(brain.requests) == 1


def test_picker_failure_is_an_error_never_the_checker_alone() -> None:
    d, _ = run({"picker": ["!timeout"], "checker": [reply(7)]})
    assert d.action == "error" and d.reason == "picker_timeout" and d.target is None


def test_checker_failure_never_points_on_the_picker_alone() -> None:
    # Two models must agree before it points: a checker with no key, no credit or
    # no network means "not sure", even when the picker is sure.
    for err in ("no_key", "no_credit", "timeout", "unreachable"):
        d, brain = run({"picker": [reply(7), reply(7)], "checker": [f"!{err}"]})
        assert d.action == "not_sure" and d.reason == "checker_failed", err
        assert d.target is None
        assert len(brain.requests) == 1


def test_checker_failure_with_picker_none_is_none() -> None:
    d, _ = run({"picker": [reply(None)], "checker": ["!no_credit"]})
    assert d.action == "none" and d.reason == "checker_failed_none"


def test_single_rule_refuses_without_high_confidence() -> None:
    d, brain = run({"picker": [reply(7, confidence="medium")]}, settings={"checker": None})
    assert d.action == "not_sure" and d.reason == "single_low_confidence"
    assert len(brain.requests) == 1


def test_single_rule_refuses_if_zoom_changes_its_mind() -> None:
    d, _ = run({"picker": [reply(7), reply(8)]}, settings={"checker": None})
    assert d.action == "not_sure" and d.reason == "single_not_confirmed"


def test_unparseable_or_unknown_box_never_points() -> None:
    d, _ = run({"picker": [reply(7), reply(7, confidence="medium")], "checker": [reply(99)]})
    assert d.rounds[0].picks[1].error == "bad_reply"
    assert d.action == "not_sure"
    d, _ = run({"picker": ["I think it's the bold button"], "checker": [reply(7)]})
    assert d.action == "error" and d.reason == "picker_bad_reply"


@pytest.mark.parametrize("status", ["elevated", "minimized", "no_app_window", "unreadable"])
def test_unreadable_windows_ask_no_model(status: str) -> None:
    d, brain = run({"picker": [reply(7)], "checker": [reply(7)]}, snap=snapshot(status=status))
    assert d.action == "cannot_see" and d.reason == f"window_{status}"
    assert brain.requests == []


def test_missing_picker_role_is_an_error() -> None:
    d, _ = run({"checker": [reply(7)]})
    assert d.action == "error" and d.reason == "no_picker"


def test_arabic_question_gets_arabic_explanation_and_risk() -> None:
    d, brain = run(
        {
            "picker": [reply(11, "Click Delete Rows.")],  # wrong language: not shown
            "checker": [reply(11, "اضغط على «حذف صفوف» لحذف الصفوف المحددة.", risk=["delete"])],
        },
        question="كيف أحذف الصفوف المحددة؟",
        lang="ar",
    )
    assert d.language == "ar" and d.action == "point"
    assert d.explanation.startswith("اضغط")
    assert d.risk == ("delete",)
    assert "Answer in Arabic." in text_of(brain, 0)
    _roles, request = brain.requests[0]
    assert request.system is not None and "Western digits" in request.system
    assert "حذف صفوف" in text_of(brain, 0)


def test_risk_comes_from_words_even_if_models_miss_it() -> None:
    d, _ = run({"picker": [reply(11)], "checker": [reply(11)]}, question="How do I delete row 4?")
    assert d.risk == ("delete",)
    d, _ = run({"picker": [reply(4, risk=["send"])], "checker": [reply(4)]}, question="Save it")
    assert d.risk == ("send",)


def test_no_explanation_when_no_model_used_the_language() -> None:
    d, _ = run(
        {"picker": [reply(7, "Bold")], "checker": [reply(7, "Bold")]},
        question="وين زر الغامق؟",
        lang="ar",
    )
    assert d.action == "point" and d.explanation == ""


def test_offscreen_candidates_are_not_offered() -> None:
    snap = snapshot()
    snap["candidates"][6]["rect"] = {"left": 5000, "top": 5000, "right": 5020, "bottom": 5020}
    d, brain = run({"picker": [reply(7)], "checker": [reply(7)]}, snap=snap)
    assert '"box": 7' not in text_of(brain, 0)
    # 7 was not shown, so a reply naming it is unusable and never becomes a point.
    assert d.action == "error" and d.reason == "picker_bad_reply"


# --- raw-vision grounder ---

CONTROLS = [
    {
        "name": "Insert Chart",
        "control_type": "Button",
        "rect": {"left": 600, "top": 82, "right": 624, "bottom": 106},
    },
    {"name": "Window", "control_type": "Pane", "rect": WINDOW.to_json()},
]


def _ground_snap() -> dict[str, Any]:
    return snapshot(candidates=[], controls=CONTROLS)


def _ground_reply(x_px: int, y_px: int) -> str:
    # 0-1000 scale of the window image
    return json.dumps(
        {
            "x": round((x_px - WINDOW.left) * 1000 / WINDOW.width),
            "y": round((y_px - WINDOW.top) * 1000 / WINDOW.height),
        }
    )


def test_grounder_point_on_a_real_control_is_confirmed_then_pointed() -> None:
    d, brain = run(
        {
            "grounder": [_ground_reply(612, 94)],
            "picker": [reply(1, "Click Insert Chart.")],
            "checker": [reply(1)],
        },
        question="How do I add a chart?",
        snap=_ground_snap(),
    )
    assert d.action == "point" and d.less_sure
    assert d.reason == "no_candidates_ground_confirmed"
    assert d.target is not None and d.target.name == "Insert Chart" and d.target.id == 0
    assert [r.kind for r in d.rounds] == ["ground", "verify"]
    point = d.rounds[0].point
    assert point is not None and abs(point[0] - 612) <= 1 and abs(point[1] - 94) <= 1
    # The grounder sees the plain window, not marks, and no box list.
    assert brain.requests[0][0] == ("grounder",)
    assert image_of(brain, 0) == (WINDOW.width, WINDOW.height)


def test_grounder_point_off_any_control_is_refused() -> None:
    d, brain = run(
        {"grounder": [_ground_reply(900, 500)], "picker": [], "checker": []},
        snap=_ground_snap(),
    )
    assert d.action == "not_sure" and d.reason == "no_candidates_ground_off_target"
    assert len(brain.requests) == 1  # the window pane is too big to count as a control


def test_grounder_point_needs_both_models_to_confirm() -> None:
    d, _ = run(
        {"grounder": [_ground_reply(612, 94)], "picker": [reply(1)], "checker": [reply(None)]},
        snap=_ground_snap(),
    )
    assert d.action == "not_sure" and d.reason == "no_candidates_ground_not_confirmed"


def test_unmarked_control_seen_by_a_model_goes_to_the_grounder() -> None:
    snap = snapshot(controls=CONTROLS)
    d, _ = run(
        {
            "picker": [reply(None, unmarked=True), reply(1)],
            "checker": [reply(None), reply(1)],
            "grounder": [_ground_reply(610, 90)],
        },
        snap=snap,
    )
    assert d.action == "point" and d.reason == "unmarked_ground_confirmed" and d.less_sure


def test_grounder_lands_on_a_candidate_keeps_its_id() -> None:
    # click(334, 74) on the 900x600 image is (300, 44): inside Italic (mark 8).
    d, brain = run(
        {
            "picker": [reply(None, unmarked=True), reply(8)],
            "checker": [reply(None), reply(8)],
            "grounder": ["click(334, 74)"],
        },
    )
    assert d.action == "point" and d.target is not None and d.target.id == 8
    assert d.target.name == "Italic" and d.less_sure
    # The verify round shows only that box, under its own number.
    assert d.rounds[2].candidate_ids == (8,)
    assert '"box": 8' in text_of(brain, 2) and '"box": 7' not in text_of(brain, 2)


def test_no_candidates_and_no_grounder_is_not_sure() -> None:
    d, brain = run({"picker": [], "checker": []}, snap=snapshot(candidates=[]))
    assert d.action == "not_sure" and d.reason == "no_candidates" and brain.requests == []


def test_grounder_sees_nothing() -> None:
    d, _ = run({"grounder": ['{"x": null, "y": null}'], "picker": []}, snap=_ground_snap())
    assert d.action == "not_sure" and d.reason == "no_candidates_ground_none"


# --- output ---


def test_decision_json_has_trace_and_no_pixels() -> None:
    d, _ = run({"picker": [reply(7), reply(7)], "checker": [reply(8), reply(7)]})
    out = d.to_json()
    text = json.dumps(out, ensure_ascii=False)
    assert out["action"] == "point" and out["target"]["id"] == 7
    assert out["risk"] == {"risky": False, "kinds": []}
    assert [p["role"] for p in out["rounds"][0]["picks"]] == ["picker", "checker"]
    assert out["rounds"][0]["picks"][1]["box"] == 8
    assert out["latency_ms"] == 200  # two rounds, roles in parallel
    assert out["usage"]["input_tokens"] == 4000
    assert "iVBOR" not in text and "bgra" not in text


def test_question_text_is_not_logged(caplog: pytest.LogCaptureFixture) -> None:
    caplog.set_level("DEBUG")
    run({"picker": [reply(7)], "checker": [reply(7)]}, question="secret plan for Q3 bold")
    assert "secret plan" not in caplog.text
    assert "action=point" in caplog.text


def _with_document(box: int) -> dict[str, Any]:
    snap = snapshot()
    for c in snap["candidates"]:
        if c["id"] == box:
            c["control_type"] = "Document"
    return snap


def test_agreement_on_a_container_needs_a_sure_picker() -> None:
    # Both settling on the sheet itself usually means neither found the control.
    d, _ = run(
        {"picker": [reply(7, confidence="medium")], "checker": [reply(7)]},
        snap=_with_document(7),
    )
    assert d.action == "not_sure" and d.reason == "container_unsure"

    d, _ = run({"picker": [reply(7)], "checker": [reply(7)]}, snap=_with_document(7))
    assert d.action == "point" and d.target is not None and d.target.id == 7


def test_a_low_confidence_picker_never_agrees() -> None:
    # The picker first says none, then gives way to the checker in the runoff.
    d, _ = run(
        {
            "picker": [reply(None, confidence="medium"), reply(7, confidence="low")],
            "checker": [reply(7), reply(7)],
        }
    )
    assert d.action == "not_sure" and d.reason == "picker_unsure"

    d, _ = run({"picker": [reply(7, confidence="low")], "checker": [reply(7)]})
    assert d.action == "not_sure" and d.reason == "picker_unsure"


def test_screen_parts_come_first_and_are_marked_for_the_cache() -> None:
    # Two questions about one screen must send the same prefix (instructions,
    # screenshot, box list) so the second one reads it from the prompt cache.
    _d1, first = run({"picker": [reply(7)], "checker": [reply(7)]}, "Make it bold")
    _d2, second = run({"picker": [reply(7)], "checker": [reply(7)]}, "Where is Bold?")
    a, b = first.requests[0][1], second.requests[0][1]
    assert a.cache_system and a.system == b.system
    image, boxes, asked = a.messages[0].parts
    assert isinstance(image, ImagePart) and not image.cache
    assert isinstance(boxes, TextPart) and boxes.cache and boxes.text.startswith("Numbered boxes")
    assert isinstance(asked, TextPart) and not asked.cache and "Make it bold" in asked.text
    assert a.messages[0].parts[:2] == b.messages[0].parts[:2]
    assert "Make it bold" not in boxes.text


def _shift(snap: dict[str, Any], box: int, dx: int) -> dict[str, Any]:
    for c in snap["candidates"]:
        if c["id"] == box:
            c["rect"]["left"] += dx
            c["rect"]["right"] += dx
    return snap


def test_a_field_reported_on_top_of_another_field_is_not_pointed_at() -> None:
    # LibreOffice's Arabic Page dialog reports the margin boxes on top of the
    # Page layout box. The pointer would land on the wrong field.
    snap = _shift(snapshot("ar"), 6, -30)  # Font Size now half over Font Name
    d, _ = run({"picker": [reply(6)], "checker": [reply(6)]}, snap=snap)
    assert d.action == "not_sure" and d.reason == "unclear_position" and d.target is None

    # Fields that sit apart, and other controls, still get pointed at.
    d, _ = run({"picker": [reply(6)], "checker": [reply(6)]})
    assert d.action == "point" and d.target is not None and d.target.id == 6
    d, _ = run({"picker": [reply(7)], "checker": [reply(7)]}, snap=_shift(snapshot(), 7, -10))
    assert d.action == "point"


def test_the_last_look_does_not_make_the_picker_sure_of_a_container() -> None:
    first = [reply(7, confidence="medium"), reply(7, confidence="medium")]
    d, _ = run(
        {"picker": [*first, reply(7)], "checker": [reply(8), reply(7), reply(7)]},
        snap=_with_document(7),
    )
    assert d.action == "not_sure" and d.reason == "container_unsure"
    assert d.rounds[-1].kind == "weigh"
