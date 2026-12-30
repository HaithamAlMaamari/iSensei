"""OpenAI and every OpenAI-compatible server: Ollama, LM Studio, H Company, gateways."""

from __future__ import annotations

from typing import Any

import httpx2
import openai

from isensei_sidecar.brain.config import ProviderConfig, RoleConfig
from isensei_sidecar.brain.providers import cannot_reach, error_from_status
from isensei_sidecar.brain.types import (
    AdapterError,
    ChatRequest,
    ChatResult,
    ImagePart,
    TextPart,
    Usage,
)

# Local servers ignore the key, but the SDK needs a non-empty string.
_LOCAL_PLACEHOLDER_KEY = "local-no-key"


class OpenAICompatProvider:
    def __init__(
        self, config: ProviderConfig, api_key: str | None, http_client: httpx2.AsyncClient | None
    ) -> None:
        self._config = config
        self._client = openai.AsyncOpenAI(
            api_key=api_key or _LOCAL_PLACEHOLDER_KEY,
            base_url=config.base_url,
            timeout=config.timeout_s,
            max_retries=1,
            http_client=http_client,
        )

    @staticmethod
    def build_messages(request: ChatRequest) -> list[dict[str, Any]]:
        messages: list[dict[str, Any]] = []
        if request.system:
            messages.append({"role": "system", "content": request.system})
        for message in request.messages:
            if message.role == "assistant":
                text = "".join(p.text for p in message.parts if isinstance(p, TextPart))
                messages.append({"role": "assistant", "content": text})
                continue
            content: list[dict[str, Any]] = []
            for part in message.parts:
                if isinstance(part, ImagePart):
                    content.append({"type": "image_url", "image_url": {"url": part.data_url()}})
                else:
                    content.append({"type": "text", "text": part.text})
            messages.append({"role": "user", "content": content})
        return messages

    async def complete(self, role: RoleConfig, request: ChatRequest) -> ChatResult:
        max_tokens = request.max_tokens or role.max_tokens
        kwargs: dict[str, Any] = {
            "model": role.model,
            "messages": self.build_messages(request),
        }
        # OpenAI itself wants max_completion_tokens; compatible servers know max_tokens.
        if self._config.base_url is None:
            kwargs["max_completion_tokens"] = max_tokens
        else:
            kwargs["max_tokens"] = max_tokens
        if role.temperature is not None:
            kwargs["temperature"] = role.temperature
        if role.effort is not None:
            kwargs["reasoning_effort"] = role.effort
        if request.json_schema is not None:
            kwargs["response_format"] = {
                "type": "json_schema",
                "json_schema": {"name": "answer", "schema": request.json_schema},
            }
        if role.timeout_s is not None:
            kwargs["timeout"] = role.timeout_s
        try:
            response = await self._client.chat.completions.create(**kwargs)
        except openai.APITimeoutError:
            raise AdapterError("timeout", "the provider did not answer in time") from None
        except openai.APIConnectionError:
            raise cannot_reach(self._config) from None
        except openai.APIStatusError as exc:
            try:
                body = exc.response.json()  # the SDK keeps only the inside of "error"
            except ValueError:
                body = exc.response.text
            raise error_from_status(exc.status_code, exc.message, body) from None
        finally:
            await self._client.close()

        if not response.choices:
            raise AdapterError("bad_response", "the provider returned no choices")
        choice = response.choices[0]
        refusal = getattr(choice.message, "refusal", None)
        if refusal:
            raise AdapterError("refused", "the model declined to answer")
        usage = response.usage
        details = getattr(usage, "prompt_tokens_details", None) if usage else None
        cached = getattr(details, "cached_tokens", None) if details else None
        return ChatResult(
            text=choice.message.content or "",
            provider=self._config.id,
            model=response.model or role.model,
            stop_reason=choice.finish_reason,
            usage=Usage(
                input_tokens=usage.prompt_tokens if usage else None,
                output_tokens=usage.completion_tokens if usage else None,
                cache_read_tokens=cached,  # automatic prefix caching, where the server has it
            ),
        )
