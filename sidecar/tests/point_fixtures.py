"""Synthetic pointing fixtures: a drawn, spreadsheet-like window (no real screenshots)
with WP2-shaped candidates, in English and Arabic."""

from __future__ import annotations

import base64
import json
from typing import Any

from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.image import Bitmap

WINDOW = Rect(100, 50, 1000, 650)  # 900 x 600, screen pixels

# id, en name, ar name, type, rect relative to the window
_CONTROLS: list[tuple[int, str, str, str, Rect]] = [
    (1, "File", "ملف", "MenuItem", Rect(4, 4, 44, 24)),
    (2, "Edit", "تحرير", "MenuItem", Rect(48, 4, 88, 24)),
    (3, "Sheet", "ورقة", "MenuItem", Rect(92, 4, 140, 24)),
    (4, "Save", "حفظ", "Button", Rect(8, 32, 32, 56)),
    (5, "Font Name", "اسم الخط", "ComboBox", Rect(40, 32, 200, 56)),
    (6, "Font Size", "حجم الخط", "ComboBox", Rect(204, 32, 254, 56)),
    (7, "Bold", "غامق", "Button", Rect(260, 32, 284, 56)),
    (8, "Italic", "مائل", "Button", Rect(288, 32, 312, 56)),
    (9, "Underline", "تسطير", "Button", Rect(316, 32, 340, 56)),
    (10, "Sort Ascending", "فرز تصاعدي", "Button", Rect(350, 32, 374, 56)),
    (11, "Delete Rows", "حذف صفوف", "Button", Rect(380, 32, 404, 56)),
    (12, "Name Box", "مربع الاسم", "ComboBox", Rect(8, 64, 108, 86)),
]


def window_image() -> Bitmap:
    img = Bitmap(WINDOW.width, WINDOW.height, bytearray(b"\xf4\xf4\xf4\xff" * WINDOW.area))
    img.fill(Rect(0, 0, 900, 28), (230, 230, 230))
    img.fill(Rect(0, 28, 900, 60), (238, 238, 238))
    for _id, _en, _ar, _t, r in _CONTROLS:
        img.fill(r, (200, 205, 215))
        img.outline(r, (120, 120, 130), 1)
    for y in range(90, 600, 20):  # grid lines
        img.fill(Rect(0, y, 900, y + 1), (210, 210, 210))
    return img


def bgra_json(img: Bitmap) -> dict[str, Any]:
    bgra = bytearray(img.rgba)
    bgra[0::4] = img.rgba[2::4]
    bgra[2::4] = img.rgba[0::4]
    return {"width": img.width, "height": img.height, "bgra": base64.b64encode(bgra).decode()}


def candidates(lang: str = "en") -> list[dict[str, Any]]:
    out = []
    for cid, en, ar, ctype, r in _CONTROLS:
        name = ar if lang == "ar" else en
        sr = r.offset(WINDOW.left, WINDOW.top)
        out.append(
            {
                "id": cid,
                "source": "uia",
                "control_type": ctype,
                "name": name,
                "rect": sr.to_json(),
                "enabled": True,
                "actionable": True,
                "masked": False,
                "script": "ar" if lang == "ar" else "latin",
            }
        )
    return out


def snapshot(lang: str = "en", status: str = "ok", **extra: Any) -> dict[str, Any]:
    snap: dict[str, Any] = {
        "status": status,
        "window": {"rect": WINDOW.to_json(), "rtl_layout": lang == "ar"},
        "candidates": candidates(lang),
        "image": bgra_json(window_image()),
    }
    snap.update(extra)
    return snap


def reply(
    box: int | None,
    answer: str = "Click Bold.",
    confidence: str = "high",
    risk: list[str] | None = None,
    unmarked: bool = False,
    also_ok: list[int] | None = None,
    done: bool | None = None,
    step: bool | None = None,
) -> str:
    return json.dumps(
        {
            **({} if done is None else {"done": done}),
            **({} if step is None else {"step_in_words": step}),
            "box": box,
            "answer": answer,
            "risk": risk or [],
            "confidence": confidence,
            "unmarked_visible": unmarked,
            "also_ok": also_ok or [],
        },
        ensure_ascii=False,
    )
