"""Whether a field holds what a model expected the person to type there.

Strict on purpose: when in doubt it says no, and the question is asked again on the new
screen, where both models see the value themselves.
"""

from __future__ import annotations

import re
import unicodedata
from decimal import Decimal

_DIGITS = str.maketrans("٠١٢٣٤٥٦٧٨٩۰۱۲۳۴۵۶۷۸۹٫", "01234567890123456789.")
# One or two digits after a comma are decimals. Three could be thousands: not a number here.
# Nor is "0199" or "+971", part of a phone number or a code, where every sign counts.
_NUMBER = re.compile(r"(-?(?!0\d)\d+(?:\.\d+|,\d{1,2})?)\s*([^\d\s.,+-][^\d]*)?")
_UNITS = {
    "سم": "cm",
    "مم": "mm",
    "بوصة": "in",
    '"': "in",
    "″": "in",
    "inch": "in",
    "inches": "in",
    "نقطة": "pt",
    "بكسل": "px",
    "pixels": "px",
    "٪": "%",
}
_KNOWN = frozenset({*_UNITS.values(), "m", "km", "pc", "pi", "°"})


def _plain(text: str) -> str:
    text = "".join(
        c for c in unicodedata.normalize("NFKC", text) if unicodedata.category(c) != "Cf"
    )
    return " ".join(text.translate(_DIGITS).split()).casefold()


def _number(text: str) -> tuple[Decimal, str] | None:
    m = _NUMBER.fullmatch(text)
    if m is None:
        return None
    unit = (m[2] or "").strip()
    return Decimal(m[1].replace(",", ".")), _UNITS.get(unit, unit)


def holds(expected: str | None, now: str | None, before: str | None) -> bool:
    """`before` is what the field held until they typed: a person who types "3" over
    "2.00 cm" means 3 cm."""
    want, have = _plain(expected or ""), _plain(now or "")
    if not want or not have:
        return False
    a, b, old = _number(want), _number(have), _number(_plain(before or ""))
    if a is None or b is None:
        return want == have
    # Only a unit of measure stays: "20" typed over "18 May" is half a date.
    unit = b[1] or (old[1] if old and old[1] in _KNOWN else "")
    return a == (b[0], unit)


__all__ = ["holds"]
