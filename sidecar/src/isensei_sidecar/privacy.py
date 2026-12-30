"""Privacy gate, sidecar side (WP7).

The Rust core already hides secrets in the screenshot and the control list
before they reach the sidecar. This module is the second line of defence on
the way out to a model:

- :func:`scrub_request` replaces secret-looking text (card numbers, IBANs, ID
  numbers, emails, API keys, "password: ..." values) in every text part of a
  request, whoever built it. Images are not touched here; the core paints over
  secrets before an image exists in a request.
- :func:`is_local_url` tells a model on this machine from a cloud one, for the
  local-only switch (``[privacy] local_only`` in the models config, or the
  ``ISENSEI_LOCAL_ONLY`` environment variable).

``find``/``scrub`` are a line-for-line port of ``src-tauri/src/privacy/detect.rs``.
Both run the shared cases in ``src-tauri/src/privacy/vectors.json``.
"""

from __future__ import annotations

import dataclasses
import ipaddress
from dataclasses import dataclass
from urllib.parse import urlsplit

from isensei_sidecar.brain.types import ChatRequest, Message, TextPart

LABELS = {
    "card": "card number",
    "iban": "bank account",
    "id_number": "ID number",
    "email": "email",
    "key": "secret key",
    "password": "password",
}


def token(kind: str) -> str:
    return f"[hidden {LABELS[kind]}]"


@dataclass(frozen=True)
class Found:
    start: int  # code point offsets
    end: int
    kind: str


def _digit(c: str) -> int | None:
    o = ord(c)
    if 0x30 <= o <= 0x39:
        return o - 0x30
    if 0x660 <= o <= 0x669:
        return o - 0x660
    if 0x6F0 <= o <= 0x6F9:
        return o - 0x6F0
    return None


def _word(c: str) -> bool:
    return c.isalnum() or c == "_"


def _ascii_alnum(c: str) -> bool:
    return c.isascii() and c.isalnum()


def _luhn(digits: list[int]) -> bool:
    total = 0
    for i, d in enumerate(reversed(digits)):
        v = d
        if i % 2 == 1:
            v *= 2
            if v > 9:
                v -= 9
        total += v
    return total % 10 == 0


@dataclass
class _Group:
    start: int
    end: int
    digits: list[int]
    sep: str | None


_DIGIT_SEPS = (" ", "-", "\u00a0", "\u202f")
_CARD_LAYOUTS = ([4, 4, 4, 4], [4, 4, 4, 4, 3], [4, 6, 5], [4, 6, 4])


def _digit_runs(text: str) -> list[list[_Group]]:
    runs: list[list[_Group]] = []
    n = len(text)
    i = 0
    while i < n:
        prev_word = i > 0 and _word(text[i - 1])
        if _digit(text[i]) is None or prev_word:
            i += 1
            continue
        groups: list[_Group] = []
        sep: str | None = None
        while True:
            start = i
            digits: list[int] = []
            while i < n:
                d = _digit(text[i])
                if d is None:
                    break
                digits.append(d)
                i += 1
            groups.append(_Group(start, i, digits, sep))
            if i + 1 < n and text[i] in _DIGIT_SEPS and _digit(text[i + 1]) is not None:
                sep = text[i]
                i += 1
                continue
            break
        if not (i < n and _word(text[i])):
            runs.append(groups)
        while i < n and _word(text[i]):
            i += 1
    return runs


def _number_kind(groups: list[_Group]) -> str | None:
    sizes = [len(g.digits) for g in groups]
    alld = [d for g in groups for d in g.digits]
    first = groups[0].digits
    if first == [7, 8, 4] and sizes == [3, 4, 7, 1]:
        return "id_number"
    if len(sizes) == 1 and sizes[0] == 15 and alld[:3] == [7, 8, 4]:
        return "id_number"
    if sizes == [3, 2, 4] and all(g.sep == "-" for g in groups[1:]):
        area = alld[0] * 100 + alld[1] * 10 + alld[2]
        if (
            area != 0
            and area != 666
            and area < 900
            and groups[1].digits != [0, 0]
            and groups[2].digits != [0, 0, 0, 0]
        ):
            return "id_number"
    card_shape = (len(sizes) == 1 and 13 <= sizes[0] <= 19) or sizes in _CARD_LAYOUTS
    if card_shape and _luhn(alld):
        return "card"
    return None


def _find_numbers(text: str, out: list[Found]) -> None:
    for groups in _digit_runs(text):
        a = 0
        while a < len(groups):
            best: tuple[int, str] | None = None
            for b in range(a, min(len(groups), a + 5)):
                kind = _number_kind(groups[a : b + 1])
                if kind is not None:
                    best = (b, kind)
            if best is not None:
                b, kind = best
                out.append(Found(groups[a].start, groups[b].end, kind))
                a = b + 1
            else:
                a += 1


def _iban_valid(alnum: list[str]) -> bool:
    if not 15 <= len(alnum) <= 34:
        return False
    rem = 0
    for c in alnum[4:] + alnum[:4]:
        u = c.upper()
        d = _digit(c)
        if d is not None:
            v = d
        elif "A" <= u <= "Z":
            v = ord(u) - 65 + 10
        else:
            return False
        rem = (rem * 100 + v) % 97 if v >= 10 else (rem * 10 + v) % 97
    return rem == 1


def _find_ibans(text: str, out: list[Found]) -> None:
    n = len(text)

    def alpha(c: str) -> bool:
        return c.isascii() and c.isalpha()

    def digit(c: str) -> bool:
        return _digit(c) is not None

    def alnum_char(c: str) -> bool:
        return alpha(c) or digit(c)

    i = 0
    while i + 4 <= n:
        starts = (
            (i == 0 or not _word(text[i - 1]))
            and alpha(text[i])
            and alpha(text[i + 1])
            and digit(text[i + 2])
            and digit(text[i + 3])
        )
        if not starts:
            i += 1
            continue
        alnum: list[str] = []
        ends: list[tuple[int, int]] = []
        # Single spaces between groups, or dashes between groups of four (product codes
        # and GUIDs have dashes too).
        group, dashed = 0, False
        j = i
        while j < n and len(alnum) < 34:
            if alnum_char(text[j]):
                alnum.append(text[j])
                j += 1
                if dashed and len(alnum) - group > 4:
                    break
                if j >= n or not alnum_char(text[j]):
                    ends.append((len(alnum), j))
            elif (
                text[j] in _DIGIT_SEPS
                and j + 1 < n
                and alnum_char(text[j + 1])
                and (text[j] != "-" or len(alnum) - group == 4)
            ):
                group, dashed = len(alnum), text[j] == "-"
                j += 1
            else:
                break
        hit = None
        for count, after in reversed(ends):
            bounded = after >= n or not _word(text[after])
            if bounded and _iban_valid(alnum[:count]):
                hit = after
                break
        if hit is not None:
            out.append(Found(i, hit, "iban"))
            i = hit
        else:
            i += 1


# Invisible direction marks, short vowels and the letter stretcher (tatweel). They
# change how Arabic looks, not what it says.
_DIRECTION_MARKS = {
    *range(0x200B, 0x2010),
    *range(0x202A, 0x202F),
    *range(0x2066, 0x206A),
    0x061C,
    0xFEFF,
}
_MARKS = {*_DIRECTION_MARKS, 0x0640, *range(0x064B, 0x0660), 0x0670}
_NO_MARKS = dict.fromkeys(_MARKS)

_TOKEN_BREAKS = set(",;:=()<>[]{}\"'") | set("،؛؟«»“”‘’…") | {chr(m) for m in _DIRECTION_MARKS}


def _token_break(c: str) -> bool:
    return c.isspace() or c in _TOKEN_BREAKS


def _is_email(t: str) -> bool:
    if "@" not in t:
        return False
    local, domain = t.split("@", 1)
    if not local or "@" in domain:
        return False
    local_ok = all(_ascii_alnum(c) or c in "._%+-" for c in local)
    labels = domain.split(".")
    domain_ok = len(labels) >= 2 and all(
        lab and all(_ascii_alnum(c) or c == "-" for c in lab) for lab in labels
    )
    tld = labels[-1]
    return (
        local_ok and domain_ok and len(tld) >= 2 and all(c.isascii() and c.isalpha() for c in tld)
    )


_KEY_PREFIXES = (
    ("sk-", 20),
    ("sk_live_", 16),
    ("rk_live_", 16),
    ("AIza", 35),
    ("ghp_", 20),
    ("gho_", 20),
    ("ghs_", 20),
    ("ghu_", 20),
    ("github_pat_", 20),
    ("xoxb-", 20),
    ("xoxp-", 20),
    ("glpat-", 20),
)


def _is_key(t: str) -> bool:
    n = len(t)

    def body_ok(start: int) -> bool:
        return all(_ascii_alnum(c) or c in "_-" for c in t[start:])

    for prefix, minimum in _KEY_PREFIXES:
        if t.startswith(prefix) and n >= minimum and body_ok(len(prefix)):
            return True
    if (
        t.startswith(("AKIA", "ASIA"))
        and n == 20
        and all((c.isascii() and c.isupper()) or "0" <= c <= "9" for c in t[4:])
    ):
        return True
    if t.startswith("eyJ"):
        parts = t.split(".")
        if len(parts) == 3 and all(
            len(p) >= 10 and all(_ascii_alnum(c) or c in "_-" for c in p) for p in parts
        ):
            return True
    if n >= 32 and all(_ascii_alnum(c) or c in "_-+/=" for c in t):
        upper = any(c.isascii() and c.isupper() for c in t)
        lower = any(c.isascii() and c.islower() for c in t)
        digits = sum(1 for c in t if "0" <= c <= "9")
        return upper and lower and digits >= 4
    return False


def _find_tokens(text: str, out: list[Found]) -> None:
    def emit(s: int, e: int) -> None:
        t = text[s:e].rstrip(".:!?")
        if not t:
            return
        if _is_email(t):
            out.append(Found(s, s + len(t), "email"))
        elif _is_key(t):
            out.append(Found(s, s + len(t), "key"))

    start: int | None = None
    for i, c in enumerate(text):
        if _token_break(c):
            if start is not None:
                emit(start, i)
                start = None
        elif start is None:
            start = i
    if start is not None:
        emit(start, len(text))


_SECRET_LABELS = (
    "password",
    "passwd",
    "pwd",
    "passcode",
    "pin",
    "كلمة المرور",
    "كلمة السر",
    "الرقم السري",
    "كلمة مرور",
    "كلمة مرور جديدة",
    "كلمة المرور الجديدة",
    "رمز المرور",
    "رقم التعريف الشخصي",
)


def _find_labelled(text: str, out: list[Found]) -> None:
    plain = text.translate(_NO_MARKS)
    if len(plain) == len(text):
        _find_labelled_plain(text, out)
        return
    # Look without the marks, then find the same place in ``text``.
    at = [i for i, c in enumerate(text) if ord(c) not in _MARKS]
    at.append(len(text))
    found: list[Found] = []
    _find_labelled_plain(plain, found)
    out.extend(Found(at[f.start], at[f.end], f.kind) for f in found)


def _find_labelled_plain(text: str, out: list[Found]) -> None:
    lower = text.lower()
    if len(lower) != len(text):
        return
    for label in _SECRET_LABELS:
        frm = 0
        while True:
            at = lower.find(label, frm)
            if at < 0:
                break
            frm = at + len(label)
            if at > 0 and _word(lower[at - 1]):
                continue
            trimmed = text[frm:].lstrip(" \t")
            if not trimmed or trimmed[0] not in ":=：":
                continue
            value = trimmed[1:].lstrip(" \t")
            vstart = len(text) - len(value)
            vlen = next((k for k, c in enumerate(value) if c.isspace()), len(value))
            if vlen > 0:
                out.append(Found(vstart, vstart + vlen, "password"))


def find(text: str) -> list[Found]:
    """All secrets in ``text``, sorted, overlaps merged (the earlier find keeps its kind)."""
    if "PRIVATE KEY-----" in text:
        return [Found(0, len(text), "key")]
    out: list[Found] = []
    _find_labelled(text, out)
    _find_tokens(text, out)
    _find_ibans(text, out)
    _find_numbers(text, out)
    out.sort(key=lambda f: (f.start, -f.end))
    merged: list[Found] = []
    for f in out:
        if merged and f.start < merged[-1].end:
            last = merged[-1]
            merged[-1] = Found(last.start, max(last.end, f.end), last.kind)
        else:
            merged.append(f)
    return merged


def scrub(text: str) -> tuple[str, list[str]]:
    """``text`` with each secret replaced by ``[hidden <kind>]``, and the kinds found."""
    found = find(text)
    if not found:
        return text, []
    parts: list[str] = []
    at = 0
    for f in found:
        parts.append(text[at : f.start])
        parts.append(token(f.kind))
        at = f.end
    parts.append(text[at:])
    return "".join(parts), [f.kind for f in found]


def scrub_request(request: ChatRequest) -> tuple[ChatRequest, int]:
    """The request with secrets hidden in the system prompt and every text part,
    and how many strings changed. Images pass through unchanged."""
    changed = 0

    def clean(s: str) -> str:
        nonlocal changed
        out, kinds = scrub(s)
        if kinds:
            changed += 1
        return out

    messages = tuple(
        Message(
            m.role,
            tuple(
                dataclasses.replace(p, text=clean(p.text)) if isinstance(p, TextPart) else p
                for p in m.parts
            ),
        )
        for m in request.messages
    )
    system = None if request.system is None else clean(request.system)
    if not changed:
        return request, 0
    return dataclasses.replace(request, messages=messages, system=system), changed


def is_local_url(url: str | None) -> bool:
    """True only for a model server on this machine (loopback address or ``localhost``).

    Checks the parsed host, so ``http://localhost.example.com`` is not local.
    """
    if not url:
        return False
    try:
        parts = urlsplit(url)
        host = parts.hostname
        _ = parts.port  # raises on a malformed port
    except ValueError:
        return False
    if parts.scheme not in ("http", "https") or not host:
        return False
    if host == "localhost":
        return True
    try:
        return ipaddress.ip_address(host).is_loopback
    except ValueError:
        return False
