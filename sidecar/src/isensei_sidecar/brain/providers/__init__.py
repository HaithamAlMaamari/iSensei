"""One small module per provider family. Each turns a :class:`ChatRequest` into
that provider's SDK call and the reply back into a :class:`ChatResult`."""

from __future__ import annotations

from typing import Protocol

import httpx2

from isensei_sidecar.brain.config import ProviderConfig, RoleConfig
from isensei_sidecar.brain.types import AdapterError, ChatRequest, ChatResult
from isensei_sidecar.redact import redact

_MAX_ERROR_CHARS = 400


class Provider(Protocol):
    async def complete(self, role: RoleConfig, request: ChatRequest) -> ChatResult: ...


def make_provider(
    config: ProviderConfig, api_key: str | None, http_client: httpx2.AsyncClient | None
) -> Provider:
    if config.kind == "anthropic":
        from isensei_sidecar.brain.providers.anthropic_provider import AnthropicProvider

        return AnthropicProvider(config, api_key, http_client)
    if config.kind == "gemini":
        from isensei_sidecar.brain.providers.gemini_provider import GeminiProvider

        return GeminiProvider(config, api_key, http_client)
    from isensei_sidecar.brain.providers.openai_provider import OpenAICompatProvider

    return OpenAICompatProvider(config, api_key, http_client)


def error_from_status(status: int | None, detail: str) -> AdapterError:
    """Map an HTTP status from any provider to one of our error codes."""
    detail = redact(detail)[:_MAX_ERROR_CHARS]
    if status in (401, 403):
        return AdapterError("auth", f"the provider rejected the key ({status}): {detail}")
    if status == 429:
        return AdapterError("rate_limit", f"rate limited: {detail}")
    if status in (408, 504):
        return AdapterError("timeout", f"the provider timed out ({status})")
    if status is not None and status >= 500:
        return AdapterError("unavailable", f"provider error {status}: {detail}")
    return AdapterError("bad_request", f"request rejected ({status}): {detail}")


def json_instruction(request: ChatRequest) -> str | None:
    """Text form of the JSON schema, for models we cannot constrain natively."""
    if request.json_schema is None:
        return None
    import json

    return "Reply with only a JSON object matching this JSON Schema:\n" + json.dumps(
        request.json_schema, ensure_ascii=False
    )
