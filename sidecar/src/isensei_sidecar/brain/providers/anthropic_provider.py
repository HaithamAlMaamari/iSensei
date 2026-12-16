"""Anthropic (Claude) through the official ``anthropic`` SDK."""

from __future__ import annotations

from typing import Any

import anthropic
import httpx2

from isensei_sidecar.brain.config import ProviderConfig, RoleConfig
from isensei_sidecar.brain.providers import error_from_status
from isensei_sidecar.brain.types import (
    AdapterError,
    ChatRequest,
    ChatResult,
    ImagePart,
    TextPart,
    Usage,
)

# The API takes at most 4 cache breakpoints per request.
MAX_CACHE_POINTS = 4
_CACHE = {"type": "ephemeral"}  # 5 minutes, renewed on every hit


class AnthropicProvider:
    def __init__(
        self, config: ProviderConfig, api_key: str | None, http_client: httpx2.AsyncClient | None
    ) -> None:
        if not api_key:
            raise AdapterError("no_key", f"no API key stored for provider '{config.id}'")
        self._config = config
        self._client = anthropic.AsyncAnthropic(
            api_key=api_key,
            base_url=config.base_url,
            timeout=config.timeout_s,
            max_retries=1,
            http_client=http_client,
        )

    @staticmethod
    def build_messages(request: ChatRequest) -> list[dict[str, Any]]:
        messages: list[dict[str, Any]] = []
        # Breakpoints left after the system prompt's; the last ones win, as they
        # cover the longest prefix.
        budget = MAX_CACHE_POINTS - (1 if request.cache_system and request.system else 0)
        marked = [p for m in request.messages for p in m.parts if p.cache]
        keep = {id(p) for p in marked[len(marked) - budget :]} if budget > 0 else set()
        for message in request.messages:
            content: list[dict[str, Any]] = []
            for part in message.parts:
                block: dict[str, Any]
                if isinstance(part, ImagePart):
                    block = {
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": part.media_type,
                            "data": part.data,
                        },
                    }
                elif isinstance(part, TextPart):
                    block = {"type": "text", "text": part.text}
                else:
                    continue
                if id(part) in keep:
                    block["cache_control"] = dict(_CACHE)
                content.append(block)
            messages.append({"role": message.role, "content": content})
        return messages

    @staticmethod
    def build_system(request: ChatRequest) -> str | list[dict[str, Any]] | None:
        if not request.system:
            return None
        if not request.cache_system:
            return request.system
        return [{"type": "text", "text": request.system, "cache_control": dict(_CACHE)}]

    async def complete(self, role: RoleConfig, request: ChatRequest) -> ChatResult:
        # Current Claude models reject `temperature` and always think adaptively;
        # `effort` is the quality/cost control.
        kwargs: dict[str, Any] = {
            "model": role.model,
            "max_tokens": request.max_tokens or role.max_tokens,
            "messages": self.build_messages(request),
        }
        system = self.build_system(request)
        if system is not None:
            kwargs["system"] = system
        output_config: dict[str, Any] = {}
        if role.effort is not None:
            output_config["effort"] = role.effort
        if request.json_schema is not None:
            output_config["format"] = {"type": "json_schema", "schema": request.json_schema}
        if output_config:
            kwargs["output_config"] = output_config
        if role.timeout_s is not None:
            kwargs["timeout"] = role.timeout_s
        try:
            response = await self._client.messages.create(**kwargs)
        except anthropic.APITimeoutError:
            raise AdapterError("timeout", "the provider did not answer in time") from None
        except anthropic.APIConnectionError:
            raise AdapterError("unavailable", "cannot reach the provider") from None
        except anthropic.APIStatusError as exc:
            raise error_from_status(exc.status_code, exc.message, exc.body) from None
        finally:
            await self._client.close()

        if response.stop_reason == "refusal":
            raise AdapterError("refused", "the model declined to answer")
        text = "".join(block.text for block in response.content if block.type == "text")
        usage = response.usage
        read = usage.cache_read_input_tokens or 0
        written = usage.cache_creation_input_tokens or 0
        return ChatResult(
            text=text,
            provider=self._config.id,
            model=response.model,
            stop_reason=response.stop_reason,
            # Anthropic counts cached input apart from `input_tokens`; add it back so
            # input_tokens is the whole prompt, as for the other providers.
            usage=Usage(
                input_tokens=usage.input_tokens + read + written,
                output_tokens=usage.output_tokens,
                cache_read_tokens=read,
                cache_write_tokens=written,
            ),
        )
