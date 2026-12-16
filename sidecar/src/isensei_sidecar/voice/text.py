"""Turn the answer shown on screen into text a voice can read.

The words stay the same: nothing is added or reworded. Only things a voice
would read badly are removed (direction marks, markdown symbols), and any
Arabic-Indic digits become Western digits, which every Arabic voice reads as
Arabic numbers (iSensei always shows Western digits).
"""

from __future__ import annotations

import re
from xml.sax.saxutils import escape

MAX_CHARS = 600

_BIDI = re.compile("[‎‏‪-‮⁦-⁩؜]")
_MARKDOWN = re.compile(r"(\*\*|__|`|^#+\s*|^\s*[-*]\s+)", re.MULTILINE)
_SPACE = re.compile(r"\s+")
_ARABIC_LETTER = re.compile("[؀-ۿݐ-ݿࢠ-ࣿ]")
_DIGITS = str.maketrans("٠١٢٣٤٥٦٧٨٩۰۱۲۳۴۵۶۷۸۹", "01234567890123456789")
_SENTENCE_END = re.compile(r"[.!?؟…](?=\s|$)")


def speakable(text: str, limit: int = MAX_CHARS) -> str:
    """The same words, cleaned for speech and kept under ``limit`` characters
    (cut at the last sentence end that fits, else at a word)."""
    text = _BIDI.sub("", text)
    text = _MARKDOWN.sub("", text)
    text = text.translate(_DIGITS)
    text = _SPACE.sub(" ", text).strip()
    if len(text) <= limit:
        return text
    head = text[:limit]
    ends = list(_SENTENCE_END.finditer(head))
    if ends and ends[-1].end() > limit // 2:
        return head[: ends[-1].end()].strip()
    return head.rsplit(" ", 1)[0].strip()


def language_of(text: str, hint: str | None = None) -> str:
    """``ar`` or ``en``: the hint when it is one of those, else by the letters."""
    if hint in ("ar", "en"):
        return hint
    return "ar" if _ARABIC_LETTER.search(text) else "en"


def ssml(text: str, voice: str) -> str:
    """Azure SSML for one voice. The language comes from the voice name (ar-AE-...)."""
    lang = "-".join(voice.split("-")[:2]) if voice.count("-") >= 2 else "en-US"
    return (
        f'<speak version="1.0" xmlns="http://www.w3.org/2001/10/synthesis" xml:lang="{lang}">'
        f'<voice name="{escape(voice, {chr(34): "&quot;"})}">{escape(text)}</voice></speak>'
    )
