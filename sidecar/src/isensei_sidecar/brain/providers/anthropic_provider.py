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
        for message in request.messages:
            content: list[dict[str, Any]] = []
            for part in message.parts:
                if isinstance(part, ImagePart):
                    content.append(
                        {
                            "type": "image",
                            "source": {
                                "type": "base64",
                                "media_type": part.media_type,
                                "data": part.data,
                            },
                        }
                    )
                elif isinstance(part, TextPart):
                    content.append({"type": "text", "text": part.text})
            messages.append({"role": message.role, "content": content})
        return messages

    async def complete(self, role: RoleConfig, request: ChatRequest) -> ChatResult:
        # Current Claude models reject `temperature` and always think adaptively;
        # `effort` is the quality/cost control.
        kwargs: dict[str, Any] = {
            "model": role.model,
            "max_tokens": request.max_tokens or role.max_tokens,
            "messages": self.build_messages(request),
        }
        if request.system:
            kwargs["system"] = request.system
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
        return ChatResult(
            text=text,
            provider=self._config.id,
            model=response.model,
            stop_reason=response.stop_reason,
            usage=Usage(
                input_tokens=response.usage.input_tokens,
                output_tokens=response.usage.output_tokens,
            ),
        )
