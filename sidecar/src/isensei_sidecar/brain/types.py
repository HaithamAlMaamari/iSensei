"""Provider-neutral request and result types, and parsing from JSON-RPC params."""

from __future__ import annotations

import base64
import binascii
from dataclasses import dataclass, field
from typing import Any, Literal

# Errors callers can act on. Messages are already redacted.
ErrorCode = Literal[
    "bad_request",  # our request was malformed or rejected by the provider
    "config",  # role or provider missing or wrong in the models config
    "no_key",  # the provider needs a key and none is stored
    "auth",  # the provider rejected the key
    "rate_limit",
    "no_credit",  # the account is out of credit, over its spend limit, or has no billing set up
    "timeout",
    "unavailable",  # network error, or something on the network answered for the provider
    "overloaded",  # the provider has too much to do or a fault of its own (5xx)
    "local_down",  # the model server on this machine isn't running
    "refused",  # the model declined to answer
    "bad_response",  # the provider answered with something we cannot read
    "local_only",  # local-only mode is on and this role uses a cloud model
]

IMAGE_TYPES = ("image/png", "image/jpeg", "image/webp")
MAX_IMAGE_BYTES = 15 * 1024 * 1024
MAX_IMAGES = 5


class AdapterError(Exception):
    def __init__(self, code: ErrorCode, message: str) -> None:
        super().__init__(message)
        self.code: ErrorCode = code
        self.message = message

    def to_json(self) -> dict[str, str]:
        return {"code": self.code, "message": self.message}


@dataclass(frozen=True)
class TextPart:
    text: str
    # True marks the end of a prefix that repeats across requests (see ChatRequest).
    cache: bool = False


@dataclass(frozen=True)
class ImagePart:
    """An image (PNG, JPEG or WebP), base64-encoded."""

    data: str
    media_type: str = "image/png"
    cache: bool = False

    def raw(self) -> bytes:
        return base64.b64decode(self.data, validate=True)

    def data_url(self) -> str:
        return f"data:{self.media_type};base64,{self.data}"


Part = TextPart | ImagePart


@dataclass(frozen=True)
class Message:
    role: Literal["user", "assistant"]
    parts: tuple[Part, ...]


@dataclass(frozen=True)
class ChatRequest:
    messages: tuple[Message, ...]
    system: str | None = None
    max_tokens: int | None = None  # None: use the role's setting
    # Ask for JSON matching this schema. Providers that cannot enforce it get it as an instruction.
    json_schema: dict[str, Any] | None = None
    # Prompt caching. ``cache_system`` says the system prompt repeats across requests,
    # and a part with ``cache=True`` ends a prefix that repeats (for example the
    # screenshot and box list, asked about several times). Providers with explicit
    # caching (Anthropic) mark those points; the others cache matching prefixes on
    # their own. Neither changes what the model reads.
    cache_system: bool = False
    # Roles that may think less for this request, to answer sooner, where the model can
    # (``brain.config.can_think_less``).
    light: tuple[str, ...] = ()


@dataclass(frozen=True)
class Usage:
    # All input tokens, cached or not, so totals compare across providers.
    input_tokens: int | None = None
    output_tokens: int | None = None
    cache_read_tokens: int | None = None  # input tokens served from the cache
    cache_write_tokens: int | None = None  # input tokens written to the cache


@dataclass(frozen=True)
class ChatResult:
    text: str
    provider: str
    model: str
    stop_reason: str | None = None
    usage: Usage = field(default_factory=Usage)
    latency_ms: int = 0

    def to_json(self) -> dict[str, Any]:
        return {
            "text": self.text,
            "provider": self.provider,
            "model": self.model,
            "stop_reason": self.stop_reason,
            "usage": {
                "input_tokens": self.usage.input_tokens,
                "output_tokens": self.usage.output_tokens,
                "cache_read_tokens": self.usage.cache_read_tokens,
                "cache_write_tokens": self.usage.cache_write_tokens,
            },
            "latency_ms": self.latency_ms,
        }


def _bad(message: str) -> AdapterError:
    return AdapterError("bad_request", message)


def _parse_part(obj: Any) -> Part:
    if not isinstance(obj, dict):
        raise _bad("each part must be an object")
    kind = obj.get("type")
    cache = obj.get("cache", False)
    if not isinstance(cache, bool):
        raise _bad("'cache' must be true or false")
    if kind == "text":
        text = obj.get("text")
        if not isinstance(text, str):
            raise _bad("text part needs a 'text' string")
        return TextPart(text, cache=cache)
    if kind == "image":
        data, media_type = obj.get("data"), obj.get("media_type", "image/png")
        if not isinstance(data, str) or media_type not in IMAGE_TYPES:
            raise _bad(f"image part needs base64 'data' and a media_type in {IMAGE_TYPES}")
        part = ImagePart(data=data, media_type=media_type, cache=cache)
        try:
            size = len(part.raw())
        except (binascii.Error, ValueError):
            raise _bad("image data is not valid base64") from None
        if size > MAX_IMAGE_BYTES:
            raise _bad(f"image larger than {MAX_IMAGE_BYTES} bytes")
        return part
    raise _bad("part type must be 'text' or 'image'")


def parse_request(obj: Any) -> ChatRequest:
    """Build a :class:`ChatRequest` from JSON-RPC params, checking every field."""
    if not isinstance(obj, dict):
        raise _bad("request must be an object")
    raw_messages = obj.get("messages")
    if not isinstance(raw_messages, list) or not raw_messages:
        raise _bad("request needs a non-empty 'messages' list")
    messages: list[Message] = []
    images = 0
    for raw in raw_messages:
        if not isinstance(raw, dict) or raw.get("role") not in ("user", "assistant"):
            raise _bad("each message needs role 'user' or 'assistant'")
        content = raw.get("content")
        if isinstance(content, str):
            parts: tuple[Part, ...] = (TextPart(content),)
        elif isinstance(content, list) and content:
            parts = tuple(_parse_part(p) for p in content)
        else:
            raise _bad("message content must be a string or a non-empty list of parts")
        images += sum(isinstance(p, ImagePart) for p in parts)
        messages.append(Message(role=raw["role"], parts=parts))
    if messages[0].role != "user":
        raise _bad("the first message must come from the user")
    if images > MAX_IMAGES:
        raise _bad(f"at most {MAX_IMAGES} images per request")
    system = obj.get("system")
    if system is not None and not isinstance(system, str):
        raise _bad("'system' must be a string")
    max_tokens = obj.get("max_tokens")
    if max_tokens is not None and (
        not isinstance(max_tokens, int) or isinstance(max_tokens, bool) or max_tokens < 1
    ):
        raise _bad("'max_tokens' must be a positive integer")
    schema = obj.get("json_schema")
    if schema is not None and not isinstance(schema, dict):
        raise _bad("'json_schema' must be an object")
    cache_system = obj.get("cache_system", False)
    if not isinstance(cache_system, bool):
        raise _bad("'cache_system' must be true or false")
    return ChatRequest(
        messages=tuple(messages),
        system=system,
        max_tokens=max_tokens,
        json_schema=schema,
        cache_system=cache_system,
    )
