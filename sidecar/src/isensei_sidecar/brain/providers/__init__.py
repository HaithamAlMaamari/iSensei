"""One small module per provider family. Each turns a :class:`ChatRequest` into
that provider's SDK call and the reply back into a :class:`ChatResult`."""

from __future__ import annotations

import json
import logging
import threading
import time
from collections.abc import Iterable
from typing import Any, Protocol

import httpx2

from isensei_sidecar.brain.config import ProviderConfig, RoleConfig
from isensei_sidecar.brain.types import AdapterError, ChatRequest, ChatResult
from isensei_sidecar.redact import redact

log = logging.getLogger(__name__)

_MAX_ERROR_CHARS = 400

# The SDKs share packages, so two threads must not import them at the same time.
_importing = threading.Lock()
# Questions waiting for a library. The loading in the background lets them go first.
_asking = 0


class Provider(Protocol):
    async def complete(self, role: RoleConfig, request: ChatRequest) -> ChatResult: ...


def _provider_class(kind: str) -> Any:
    """The class for a provider family. Imports its SDK, which takes seconds the first time."""
    with _importing:
        if kind == "anthropic":
            from isensei_sidecar.brain.providers.anthropic_provider import AnthropicProvider

            return AnthropicProvider
        if kind == "gemini":
            from isensei_sidecar.brain.providers.gemini_provider import GeminiProvider

            return GeminiProvider
        from isensei_sidecar.brain.providers.openai_provider import OpenAICompatProvider

        return OpenAICompatProvider


def make_provider(
    config: ProviderConfig, api_key: str | None, http_client: httpx2.AsyncClient | None
) -> Provider:
    global _asking
    _asking += 1
    try:
        cls = _provider_class(config.kind)
    finally:
        _asking -= 1
    provider: Provider = cls(config, api_key, http_client)
    return provider


def load_ahead(kinds: Iterable[str]) -> threading.Thread:
    """Imports the SDKs in the background, so that the first question doesn't wait for them.
    A question asked meanwhile waits for the one being loaded and for its own, not for the
    rest. Calls no provider."""
    wanted = list(dict.fromkeys(kinds))

    def load() -> None:
        started = time.monotonic()
        for kind in wanted:
            while _asking:
                time.sleep(0.02)
            try:
                _provider_class(kind)
            except Exception:  # the question that needs it reports the problem
                log.exception("could not load the %s library", kind)
        log.info("model libraries ready after %d ms", (time.monotonic() - started) * 1000)

    thread = threading.Thread(target=load, name="load-providers")
    thread.start()
    return thread


# Words providers use when the account, not the request, is the problem. Checked
# against the error message and body, lowercased.
#   Anthropic: 402 billing_error; 400 "credit balance is too low";
#              429 error_code enforced_spend_limit_reached
#   OpenAI:    429 code insufficient_quota ("check your plan and billing details")
#   Gemini:    402 "prepayment credits are depleted"; 403 "requires billing to be enabled"
#   Gateways:  402 "insufficient credits"
_BILLING_MARKERS = (
    "insufficient_quota",
    "credit balance",
    "credits are depleted",
    "insufficient credit",
    "insufficient_credit",
    "out of credit",
    "prepayment",
    "payment required",
    "spend_limit",
    "spend limit",
)
# Gemini's ordinary per-minute 429 also says "check your plan and billing details",
# so a bare "billing" only counts when the status is not 429.
_WEAK_BILLING_MARKERS = ("billing",)


def _is_billing(status: int | None, detail: str, body: Any) -> bool:
    if status == 402:
        return True
    if status not in (400, 403, 429):
        return False
    text = f"{detail} {_body_text(body)}".lower()
    if any(marker in text for marker in _BILLING_MARKERS):
        return True
    return status != 429 and any(marker in text for marker in _WEAK_BILLING_MARKERS)


# Words providers use for a wrong key when they answer 400 instead of 401/403.
#   Gemini: 400 INVALID_ARGUMENT "API key not valid. Please pass a valid API key."
#           with reason API_KEY_INVALID in the details.
_BAD_KEY_MARKERS = (
    "api_key_invalid",
    "api key not valid",
    "api key not found",
    "invalid api key",
    "invalid_api_key",
    "incorrect api key",
)


def _body_text(body: Any) -> str:
    try:
        return json.dumps(body, ensure_ascii=False) if body is not None else ""
    except (TypeError, ValueError):
        return str(body)


def _is_bad_key(status: int | None, detail: str, body: Any) -> bool:
    if status != 400:
        return False
    text = f"{detail} {_body_text(body)}".lower()
    return any(marker in text for marker in _BAD_KEY_MARKERS)


def _is_blocked(status: int | None, body: Any) -> bool:
    """A 403 that isn't the provider's, which answers in JSON: a company's web filter
    sends a page of its own. ``body`` is text when it wasn't JSON."""
    if status != 403 or not isinstance(body, str):
        return False
    text = body.lower()
    return not any(marker in text for marker in (*_BILLING_MARKERS, *_BAD_KEY_MARKERS))


def cannot_reach(config: ProviderConfig) -> AdapterError:
    if config.is_local:
        return AdapterError("local_down", "cannot reach the local model server")
    return AdapterError("unavailable", "cannot reach the provider")


def error_from_status(status: int | None, detail: str, body: Any = None) -> AdapterError:
    """Map an HTTP error from any provider to one of our error codes.

    ``body`` is the parsed error body, when the SDK has one, or its text when it isn't
    JSON; it carries the provider's own error type, which tells billing apart from bad
    requests.
    """
    if _is_blocked(status, body):
        return AdapterError("unavailable", "something on the network blocked the provider (403)")
    if _is_billing(status, detail, body):
        detail = redact(detail)[:_MAX_ERROR_CHARS]
        return AdapterError("no_credit", f"the provider account has no credit ({status}): {detail}")
    detail = redact(detail)[:_MAX_ERROR_CHARS]
    if status == 403 and "model_not_found" in _body_text(body):  # OpenAI: no access to it
        return AdapterError("bad_request", f"request rejected ({status}): {detail}")
    if status in (401, 403) or _is_bad_key(status, detail, body):
        return AdapterError("auth", f"the provider rejected the key ({status}): {detail}")
    if status == 429:
        return AdapterError("rate_limit", f"rate limited: {detail}")
    if status in (408, 504):
        return AdapterError("timeout", f"the provider timed out ({status})")
    if status is not None and status >= 500:
        return AdapterError("overloaded", f"provider error {status}: {detail}")
    return AdapterError("bad_request", f"request rejected ({status}): {detail}")


def json_instruction(request: ChatRequest) -> str | None:
    """Text form of the JSON schema, for models we cannot constrain natively."""
    if request.json_schema is None:
        return None
    import json

    return "Reply with only a JSON object matching this JSON Schema:\n" + json.dumps(
        request.json_schema, ensure_ascii=False
    )
