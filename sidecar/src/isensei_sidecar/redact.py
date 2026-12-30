"""Keep API keys out of logs, error messages and anything written to stdout or stderr.

Every key the sidecar reads from the keychain is registered here, and every log
record and every error sent back over JSON-RPC passes through :func:`redact`.
Common key shapes are masked too, as a second line of defence.
"""

from __future__ import annotations

import logging
import re
import threading
from typing import Any

MASK = "[redacted]"

# Shapes of common provider keys. Masked even if they were never registered.
_PATTERNS = [
    re.compile(r"sk-ant-[A-Za-z0-9_\-]{8,}"),
    re.compile(r"sk-[A-Za-z0-9_\-]{16,}"),
    re.compile(r"AIza[0-9A-Za-z_\-]{30,}"),
    re.compile(r"(?i)(bearer\s+)[A-Za-z0-9._\-]{12,}"),
    re.compile(
        r"(?i)((?:api[_-]?key|x-api-key|x-goog-api-key)[\"']?\s*[:=]\s*[\"']?)[^\s\"',&]{8,}"
    ),
]

# A field with one of these names holds a key, whatever the key looks like.
_KEY_FIELD = re.compile(r"(?i)(?:x-|x-goog-)?api[_-]?key")

# Image data (base64) is never logged: it may be a screenshot.
_IMAGE_DATA = re.compile(r"[A-Za-z0-9+/=_\-]{200,}")
IMAGE_MASK = "[image data]"

# Model SDKs log whole request bodies (screenshots, questions) at DEBUG. Keep them
# quiet. httpx2 only logs method, URL and status, which the key tests rely on.
QUIET_LOGGERS = ("anthropic", "openai", "google_genai", "google.genai")

_lock = threading.Lock()
_secrets: set[str] = set()

# Very short values would mask ordinary words, so we only track real-looking keys.
_MIN_SECRET_LEN = 8


def register_secret(value: str) -> None:
    """Remember a secret so it is masked wherever it appears later."""
    if len(value) >= _MIN_SECRET_LEN:
        with _lock:
            _secrets.add(value)


def forget_secret(value: str) -> None:
    with _lock:
        _secrets.discard(value)


def redact(text: str) -> str:
    """Return ``text`` with every known secret and key-shaped string masked."""
    with _lock:
        known = sorted(_secrets, key=len, reverse=True)
    for secret in known:
        if secret in text:
            text = text.replace(secret, MASK)
    for pattern in _PATTERNS:
        if pattern.groups:
            text = pattern.sub(lambda m: m.group(1) + MASK, text)
        else:
            text = pattern.sub(MASK, text)
    return text


def redact_values(value: Any) -> Any:
    """``value`` with every string in it redacted. Use it before writing JSON: a mask on
    the finished line could take a quote or a backslash with it and break the line."""
    if isinstance(value, str):
        return redact(value)
    if isinstance(value, dict):
        return {
            redact_values(k): MASK
            if isinstance(k, str) and isinstance(v, str) and v and _KEY_FIELD.fullmatch(k)
            else redact_values(v)
            for k, v in value.items()
        }
    if isinstance(value, list | tuple):
        return [redact_values(v) for v in value]
    return value


class RedactingFilter(logging.Filter):
    """Logging filter that renders the message, redacts it and drops the args."""

    def filter(self, record: logging.LogRecord) -> bool:
        message = record.getMessage()
        if record.exc_info:
            message += "\n" + logging.Formatter().formatException(record.exc_info)
            record.exc_info = None
            record.exc_text = None
        if record.stack_info:
            message += "\n" + record.stack_info
            record.stack_info = None
        record.msg = _IMAGE_DATA.sub(IMAGE_MASK, redact(message))
        record.args = None
        return True


def setup_logging(level: int = logging.INFO) -> None:
    """Send all logs to stderr (stdout carries JSON-RPC only), redacted."""
    handler = logging.StreamHandler()  # stderr
    handler.addFilter(RedactingFilter())
    handler.setFormatter(logging.Formatter("%(levelname)s %(name)s: %(message)s"))
    root = logging.getLogger()
    for old in list(root.handlers):
        root.removeHandler(old)
    root.addHandler(handler)
    root.setLevel(level)
    for name in QUIET_LOGGERS:
        logging.getLogger(name).setLevel(max(level, logging.WARNING))
