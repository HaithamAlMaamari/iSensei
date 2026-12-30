"""Google Gemini through the official ``google-genai`` SDK."""

from __future__ import annotations

from typing import Any

import httpx2
from google import genai
from google.genai import errors as genai_errors
from google.genai import types

from isensei_sidecar.brain.config import ProviderConfig, RoleConfig, can_think_less
from isensei_sidecar.brain.providers import cannot_reach, error_from_status
from isensei_sidecar.brain.types import (
    AdapterError,
    ChatRequest,
    ChatResult,
    ImagePart,
    TextPart,
    Usage,
)

_BLOCKED = {"SAFETY", "PROHIBITED_CONTENT", "BLOCKLIST", "SPII", "IMAGE_SAFETY"}


class GeminiProvider:
    def __init__(
        self, config: ProviderConfig, api_key: str | None, http_client: httpx2.AsyncClient | None
    ) -> None:
        if not api_key:
            raise AdapterError("no_key", f"no API key stored for provider '{config.id}'")
        self._config = config
        http_options = types.HttpOptions(
            base_url=config.base_url,
            timeout=int(config.timeout_s * 1000),
            httpx_async_client=http_client,
        )
        self._client = genai.Client(api_key=api_key, http_options=http_options)

    @staticmethod
    def build_contents(request: ChatRequest) -> list[types.Content]:
        contents: list[types.Content] = []
        for message in request.messages:
            parts: list[types.Part] = []
            for part in message.parts:
                if isinstance(part, ImagePart):
                    parts.append(types.Part.from_bytes(data=part.raw(), mime_type=part.media_type))
                elif isinstance(part, TextPart):
                    parts.append(types.Part.from_text(text=part.text))
            role = "model" if message.role == "assistant" else "user"
            contents.append(types.Content(role=role, parts=parts))
        return contents

    async def complete(self, role: RoleConfig, request: ChatRequest) -> ChatResult:
        config: dict[str, Any] = {
            "max_output_tokens": request.max_tokens or role.max_tokens,
            # We send no tools, so automatic function calling stays off.
            "automatic_function_calling": types.AutomaticFunctionCallingConfig(disable=True),
        }
        if request.system:
            config["system_instruction"] = request.system
        if role.temperature is not None:
            config["temperature"] = role.temperature
        if role.name in request.light and can_think_less(role):
            config["thinking_config"] = types.ThinkingConfig(thinking_level=types.ThinkingLevel.LOW)
        if request.json_schema is not None:
            config["response_mime_type"] = "application/json"
            config["response_json_schema"] = request.json_schema
        if role.timeout_s is not None:
            config["http_options"] = types.HttpOptions(timeout=int(role.timeout_s * 1000))
        try:
            response = await self._client.aio.models.generate_content(
                model=role.model,
                contents=self.build_contents(request),
                config=types.GenerateContentConfig(**config),
            )
        except genai_errors.APIError as exc:
            body = exc.details
            if isinstance(body, dict) and set(body) == {"message", "status"}:
                body = body["message"]  # the SDK's own wrapping of a reply that wasn't JSON
            raise error_from_status(exc.code, exc.message or exc.status or "", body) from None
        except httpx2.TimeoutException:
            raise AdapterError("timeout", "the provider did not answer in time") from None
        except httpx2.TransportError:
            raise cannot_reach(self._config) from None
        finally:
            await self._client.aio.aclose()

        feedback = response.prompt_feedback
        if feedback is not None and feedback.block_reason is not None:
            raise AdapterError("refused", "the model declined to answer")
        if not response.candidates:
            raise AdapterError("bad_response", "the provider returned no candidates")
        finish = response.candidates[0].finish_reason
        finish_name = finish.value if finish is not None else None
        if finish_name in _BLOCKED:
            raise AdapterError("refused", "the model declined to answer")
        usage = response.usage_metadata
        return ChatResult(
            text=response.text or "",
            provider=self._config.id,
            model=response.model_version or role.model,
            stop_reason=finish_name,
            usage=Usage(
                input_tokens=usage.prompt_token_count if usage else None,
                # Thinking is billed as output, so it counts here too.
                output_tokens=(
                    (usage.candidates_token_count or 0) + (usage.thoughts_token_count or 0)
                    if usage
                    else None
                ),
                # Gemini caches repeated prefixes on its own (implicit caching);
                # prompt_token_count already includes these.
                cache_read_tokens=(usage.cached_content_token_count or 0) if usage else None,
            ),
        )
