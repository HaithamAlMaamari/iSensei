"""Match expected targets to the candidates WP2 read from a captured screen.

Matching uses control type and name (per UI language), never coordinates.
Names are normalised first: case, accelerator marks, trailing shortcuts like
"(Ctrl+B)", ellipses, direction marks, and Arabic diacritics and letter variants.
"""

from __future__ import annotations

import hashlib
import json
import re
import unicodedata
from typing import Any

from isensei_bench.model import Screen, Target

_INVISIBLE = dict.fromkeys(
    [0x200B, 0x200C, 0x200D, 0x200E, 0x200F, 0xFEFF, *range(0x202A, 0x202F), *range(0x2066, 0x206A)]
)
_ARABIC_MARKS = re.compile("[ً-ٰٟـ]")  # diacritics and tatweel
# LibreOffice writes some numbers in Arabic digits; targets always use 0 to 9.
_ARABIC_DIGITS = {0x660 + n: str(n) for n in range(10)}
_ARABIC_LETTERS = str.maketrans({"أ": "ا", "إ": "ا", "آ": "ا", "ٱ": "ا", "ى": "ي"})
_SHORTCUT = re.compile(
    r"\s*[\(（]\s*(ctrl|alt|shift|win|cmd|f\d{1,2})\b[^)）]*[\)）]\s*$", re.IGNORECASE
)
_TAB_SHORTCUT = re.compile(r"\t.*$")
_ACCEL = re.compile(r"[~](?=\S)|&(?=[^\s&])")
_ELLIPSIS = re.compile(r"\s*(\.\.\.|…)\s*$")
_SPACES = re.compile(r"\s+")


def normalise(text: str) -> str:
    s = unicodedata.normalize("NFKC", text).translate(_INVISIBLE)
    s = _TAB_SHORTCUT.sub("", s)
    s = _SHORTCUT.sub("", s)
    s = _ACCEL.sub("", s)
    s = _ELLIPSIS.sub("", s)
    s = _ARABIC_MARKS.sub("", s).translate(_ARABIC_LETTERS | _ARABIC_DIGITS)
    s = _SPACES.sub(" ", s).strip()
    return s.casefold()


def name_matches(pattern: str, name: str) -> bool:
    """``Name*`` matches by prefix, ``*`` matches any name (even none), ``""`` matches
    only an unnamed control; anything else must equal the whole name."""
    n = normalise(name)
    if pattern == "*":
        return True
    if pattern == "":
        return n == ""
    if not n:
        return False
    if pattern.endswith("*"):
        p = normalise(pattern[:-1])
        return bool(p) and n.startswith(p)
    return n == normalise(pattern)


def target_matches(
    target: Target, cand: dict[str, Any], ui: str, screen: Screen | None = None
) -> bool:
    """Whether ``cand`` is this target. With ``screen``, a target's ``section`` is
    checked too; without it (an old result whose screen changed) it is ignored."""
    ctype = str(cand.get("control_type") or "")
    if target.types and ctype not in target.types:
        return False
    if target.automation_id and str(cand.get("automation_id") or "") == target.automation_id:
        return True
    patterns = target.names.get(ui, ())
    if not patterns:
        return False
    # OCR text inside a box is used only when the box has no name of its own:
    # OCR sometimes attaches a neighbour's words to a named button.
    name = str(cand.get("name") or "")
    label = name if normalise(name) else str(cand.get("ocr_text") or "")
    if not any(name_matches(p, label) for p in patterns):
        return False
    within = target.containers.get(ui, ())
    if within:
        containers = [str(c) for c in cand.get("containers") or []]
        if not any(name_matches(p, c) for p in within for c in containers):
            return False
    if screen is not None and target.section.get(ui):
        return in_section(target.section[ui], screen, int(cand.get("id", 0)))
    return True


def in_section(headers: tuple[str, ...], screen: Screen, cid: int) -> bool:
    """Whether mark ``cid`` sits in the panel headed by one of ``headers``: after that
    header in reading order and before the next control of the header's type (the
    next panel's header). For panels the accessibility tree does not group, such as
    the sidebar's Character and Number Format panels."""
    cands = sorted(screen.candidates, key=lambda c: int(c.get("id", 0)))
    for i, c in enumerate(cands):
        # A toolbar can have the same name as a panel, and is not a panel's title.
        if c.get("control_type") == "ToolBar":
            continue
        if not any(name_matches(h, str(c.get("name") or "")) for h in headers):
            continue
        start = int(c["id"])
        end = None
        for nxt in cands[i + 1 :]:
            if nxt.get("control_type") == c.get("control_type"):
                end = int(nxt["id"])
                break
        if start < cid and (end is None or cid < end):
            return True
    return False


def resolve(target: Target, screen: Screen) -> list[int]:
    """Ids of the candidates on ``screen`` that are this target."""
    return [int(c["id"]) for c in screen.candidates if target_matches(target, c, screen.ui, screen)]


def candidate_at(screen: Screen, x: float, y: float) -> dict[str, Any] | None:
    """The smallest candidate whose rectangle holds the point (screen pixels)."""
    best: dict[str, Any] | None = None
    best_area = -1
    for c in screen.candidates:
        r = c.get("rect") or {}
        left, top = r.get("left", 0), r.get("top", 0)
        right, bottom = r.get("right", 0), r.get("bottom", 0)
        if left <= x < right and top <= y < bottom:
            area = (right - left) * (bottom - top)
            if best is None or area < best_area:
                best, best_area = c, area
    return best


def near_misses(target: Target, screen: Screen, limit: int = 6) -> list[dict[str, Any]]:
    """Candidates that might be this target under another name, to help fix the catalogue."""
    patterns = [normalise(p.rstrip("*")) for p in target.names.get(screen.ui, ())]
    other = [normalise(p.rstrip("*")) for lang, ps in target.names.items() for p in ps]
    scored: list[tuple[int, dict[str, Any]]] = []
    for c in screen.candidates:
        name = normalise(str(c.get("name") or ""))
        if not name:
            continue
        score = 0
        if target.types and c.get("control_type") in target.types:
            score += 1
        for p in patterns + other:
            if p and (p in name or name in p):
                score += 3
                break
        if score >= 3 or (score and len(screen.candidates) < 40):
            scored.append((score, c))
    scored.sort(key=lambda sc: -sc[0])
    return [c for _, c in scored[:limit]]


def screen_digest(screen: Screen) -> str:
    """Short hash of a screen's candidates: tells whether a result's screen changed."""
    h = hashlib.sha256(json.dumps(screen.candidates, sort_keys=True).encode("utf-8"))
    return h.hexdigest()[:12]
