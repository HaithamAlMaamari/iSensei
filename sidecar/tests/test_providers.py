"""Each provider family, end to end through the Brain, against recorded responses."""

import asyncio
import json
import threading
import time
from dataclasses import replace
from typing import Any

import httpx2
import pytest

from isensei_sidecar.brain import Brain, providers
from isensei_sidecar.brain.config import RoleConfig, builtin_config
from isensei_sidecar.brain.providers.anthropic_provider import AnthropicProvider
from isensei_sidecar.brain.types import ChatRequest, ImagePart, Message, TextPart
from tests.conftest import KEYS, PNG_1PX, FakeServer, question, recorded

ANTHROPIC = "api.anthropic.com"
GEMINI = "generativelanguage.googleapis.com"
HCOMPANY = "api.hcompany.ai"


def test_anthropic_picker(brain: Brain, server: FakeServer) -> None:
    server.serve(ANTHROPIC, "anthropic_messages.json")
    result = asyncio.run(brain.ask("picker", question(schema=True)))

    assert json.loads(result.text) == {"answer": "اضغط زر غامق", "box": 7, "risk": False}
    assert (result.provider, result.model, result.stop_reason) == (
        "anthropic",
        "claude-opus-5-5",
        "end_turn",
    )
    assert (result.usage.input_tokens, result.usage.output_tokens) == (1520, 48)

    sent = server.body(ANTHROPIC)
    assert sent["model"] == "claude-opus-5-5"
    assert sent["system"] == "You point at one numbered box or say none."
    assert "temperature" not in sent  # current Claude models reject it
    assert sent["output_config"]["effort"] == "high"
    assert sent["output_config"]["format"]["type"] == "json_schema"
    image, text = sent["messages"][0]["content"]
    assert image == {
        "type": "image",
        "source": {"type": "base64", "media_type": "image/png", "data": PNG_1PX},
    }
    assert text == {"type": "text", "text": "Where is the Bold button?"}
    assert server.request(ANTHROPIC).headers["authorization"] == f"Bearer {KEYS['anthropic']}"


def test_gemini_checker(brain: Brain, server: FakeServer) -> None:
    server.serve(GEMINI, "gemini_generate.json")
    result = asyncio.run(brain.ask("checker", question(schema=True)))

    assert json.loads(result.text)["box"] == 7
    assert (result.provider, result.model, result.stop_reason) == (
        "gemini",
        "gemini-3.6-flash",
        "STOP",
    )
    assert (result.usage.input_tokens, result.usage.output_tokens) == (1301, 19)

    request = server.request(GEMINI)
    assert request.url.path.endswith("/models/gemini-3.6-flash:generateContent")
    assert request.headers["x-goog-api-key"] == KEYS["gemini"]
    sent = server.body(GEMINI)
    parts = sent["contents"][0]["parts"]
    inline = parts[0].get("inline_data") or parts[0]["inlineData"]
    assert inline["data"] == PNG_1PX
    assert (inline.get("mime_type") or inline.get("mimeType")) == "image/png"
    assert parts[1]["text"] == "Where is the Bold button?"
    system = sent.get("system_instruction") or sent["systemInstruction"]
    assert system["parts"][0]["text"].startswith("You point")
    generation = sent.get("generation_config") or sent["generationConfig"]
    assert (generation.get("response_mime_type") or generation["responseMimeType"]) == (
        "application/json"
    )


def test_gemini_thinks_less_only_when_the_request_says_so(brain: Brain, server: FakeServer) -> None:
    def thinking(**change: Any) -> Any:
        server.seen.clear()
        server.serve(GEMINI, "gemini_generate.json")
        asyncio.run(brain.ask("checker", replace(question(), **change)))
        body = server.body(GEMINI)
        generation = body.get("generation_config") or body.get("generationConfig") or {}
        return generation.get("thinking_config") or generation.get("thinkingConfig")

    assert thinking() is None
    assert thinking(light=("picker",)) is None
    assert "LOW" in str(thinking(light=("checker",))).upper()


def test_openai_compatible_grounder(brain: Brain, server: FakeServer) -> None:
    server.serve(HCOMPANY, "openai_chat.json")
    result = asyncio.run(brain.ask("grounder", question()))

    assert result.text.startswith('{"answer": "Click Bold"')
    assert (result.provider, result.model) == ("hcompany", "holo4-35b-a3b")
    assert (result.usage.input_tokens, result.usage.output_tokens) == (980, 21)

    request = server.request(HCOMPANY)
    assert str(request.url) == "https://api.hcompany.ai/v1/chat/completions"
    assert request.headers["authorization"] == f"Bearer {KEYS['hcompany']}"
    sent = server.body(HCOMPANY)
    assert sent["max_tokens"] == 1024  # compatible servers get max_tokens
    assert sent["messages"][0] == {
        "role": "system",
        "content": "You point at one numbered box or say none.",
    }
    image, text = sent["messages"][1]["content"]
    assert image["image_url"]["url"] == f"data:image/png;base64,{PNG_1PX}"
    assert text == {"type": "text", "text": "Where is the Bold button?"}


def test_local_ollama_needs_no_key(brain: Brain, server: FakeServer) -> None:
    server.serve("localhost", "openai_chat.json")
    roles = dict(brain.config.roles)
    roles["picker"] = RoleConfig("picker", provider="ollama", model="qwen3.8:27b", temperature=0)
    brain.config = replace(brain.config, roles=roles)

    result = asyncio.run(brain.ask("picker", question()))

    assert result.provider == "ollama"
    request = server.request("localhost")
    assert str(request.url) == "http://localhost:11434/v1/chat/completions"
    assert server.body("localhost")["temperature"] == 0


def test_official_openai_uses_max_completion_tokens(brain: Brain, server: FakeServer) -> None:
    server.serve("api.openai.com", "openai_chat.json")
    roles = dict(brain.config.roles)
    roles["checker"] = RoleConfig("checker", provider="openai", model="gpt-6", effort="high")
    brain.config = replace(brain.config, roles=roles)

    asyncio.run(brain.ask("checker", question(schema=True)))

    sent = server.body("api.openai.com")
    assert sent["max_completion_tokens"] == 2048
    assert "max_tokens" not in sent
    assert sent["reasoning_effort"] == "high"
    assert sent["response_format"]["type"] == "json_schema"


def test_two_providers_one_question_with_images(brain: Brain, server: FakeServer) -> None:
    """The proposed default: two model families answer the same question at once."""
    server.serve(ANTHROPIC, "anthropic_messages.json")
    server.serve(GEMINI, "gemini_generate.json")
    server.serve(HCOMPANY, "openai_chat.json")

    outcomes = asyncio.run(brain.ask_roles(["picker", "checker", "grounder"], question()))

    assert [o.role for o in outcomes] == ["picker", "checker", "grounder"]
    assert all(o.result is not None for o in outcomes)
    assert {o.result.provider for o in outcomes if o.result} == {
        "anthropic",
        "gemini",
        "hcompany",
    }
    assert all(json.loads(o.result.text)["box"] == 7 for o in outcomes if o.result)


def test_swap_roles_by_config(brain: Brain, server: FakeServer) -> None:
    """Which model plays which role is config only."""
    server.serve(ANTHROPIC, "anthropic_messages.json")
    server.serve(GEMINI, "gemini_generate.json")
    roles = dict(brain.config.roles)
    roles["picker"], roles["checker"] = (
        replace(roles["checker"], name="picker"),
        replace(roles["picker"], name="checker"),
    )
    brain.config = replace(brain.config, roles=roles)

    picker, checker = asyncio.run(brain.ask_roles(["picker", "checker"], question()))

    assert picker.result is not None and picker.result.provider == "gemini"
    assert checker.result is not None and checker.result.provider == "anthropic"


def test_transport_is_mocked_not_live(server: FakeServer) -> None:
    # Guard: the fake server answers 404 for anything unrecorded, so no test can go live.
    response = server.handler(httpx2.Request("POST", "https://example.com/"))
    assert response.status_code == 404


def test_anthropic_marks_cache_points_and_counts_cached_input(
    brain: Brain, server: FakeServer
) -> None:
    server.serve(ANTHROPIC, "anthropic_cached.json")
    request = replace(
        question(),
        cache_system=True,
        messages=(
            Message(
                role="user",
                parts=(
                    ImagePart(PNG_1PX),
                    TextPart("<boxes>...</boxes>", cache=True),
                    TextPart("Where is the Bold button?"),
                ),
            ),
        ),
    )
    result = asyncio.run(brain.ask("picker", request))

    # The whole prompt, the part read from the cache, and what was written to it.
    assert result.usage.input_tokens == 5230
    assert (result.usage.cache_read_tokens, result.usage.cache_write_tokens) == (5200, 0)

    sent = server.body(ANTHROPIC)
    ephemeral = {"type": "ephemeral"}
    assert sent["system"] == [
        {
            "type": "text",
            "text": "You point at one numbered box or say none.",
            "cache_control": ephemeral,
        }
    ]
    image, boxes, asked = sent["messages"][0]["content"]
    assert "cache_control" not in image
    assert boxes == {"type": "text", "text": "<boxes>...</boxes>", "cache_control": ephemeral}
    assert asked == {"type": "text", "text": "Where is the Bold button?"}


def test_anthropic_without_cache_points_sends_plain_system(
    brain: Brain, server: FakeServer
) -> None:
    server.serve(ANTHROPIC, "anthropic_messages.json")
    result = asyncio.run(brain.ask("picker", question()))
    sent = server.body(ANTHROPIC)
    assert isinstance(sent["system"], str)
    assert all("cache_control" not in b for b in sent["messages"][0]["content"])
    assert (result.usage.cache_read_tokens, result.usage.cache_write_tokens) == (0, 0)


def test_anthropic_keeps_at_most_four_cache_points() -> None:
    parts = tuple(TextPart(f"part {i}", cache=True) for i in range(6))
    request = ChatRequest(
        system="s", cache_system=True, messages=(Message(role="user", parts=parts),)
    )
    blocks = AnthropicProvider.build_messages(request)[0]["content"]
    marked = [b["text"] for b in blocks if "cache_control" in b]
    assert marked == ["part 3", "part 4", "part 5"]  # 3 here + 1 on the system prompt


def test_gemini_reports_implicitly_cached_input(brain: Brain, server: FakeServer) -> None:
    status, body = recorded("gemini_generate.json")
    body["usageMetadata"]["cachedContentTokenCount"] = 1024
    server.routes[GEMINI] = lambda _req: httpx2.Response(status, json=body)
    result = asyncio.run(brain.ask("checker", question(schema=True)))
    assert result.usage.input_tokens == 1301  # Gemini's count already includes the cached part
    assert result.usage.cache_read_tokens == 1024


def test_gemini_counts_thinking_as_output(brain: Brain, server: FakeServer) -> None:
    status, body = recorded("gemini_generate.json")
    body["usageMetadata"]["thoughtsTokenCount"] = 300
    server.routes[GEMINI] = lambda _req: httpx2.Response(status, json=body)
    result = asyncio.run(brain.ask("checker", question(schema=True)))
    assert result.usage.output_tokens == 19 + 300


def test_the_libraries_of_the_models_in_use_load_ahead(monkeypatch: pytest.MonkeyPatch) -> None:
    loaded: list[str] = []

    def load(kind: str) -> None:
        loaded.append(kind)
        if kind == "gemini":
            raise ImportError("broken install")

    monkeypatch.setattr(providers, "_provider_class", load)
    config = builtin_config()
    providers.load_ahead(config.kinds_in_use()).join(5)
    # The picker's first, each once, and a broken one doesn't stop the rest.
    assert loaded == ["anthropic", "gemini", "openai"]
    # With local models only, no cloud library is needed.
    assert replace(config, local_only=True).kinds_in_use() == []


def test_a_question_does_not_wait_for_the_libraries_it_does_not_need(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    done: list[str] = []
    started, go_on = threading.Event(), threading.Event()

    def load(kind: str) -> Any:
        with providers._importing:
            if not done:
                started.set()
                go_on.wait(5)
            done.append(kind)
        return lambda *_: kind

    monkeypatch.setattr(providers, "_provider_class", load)
    loading = providers.load_ahead(["anthropic", "gemini", "openai"])
    assert started.wait(5)
    config = replace(next(iter(builtin_config().providers.values())), kind="anthropic")
    asked = threading.Thread(
        target=lambda: done.append(f"asked {providers.make_provider(config, None, None)}")
    )
    asked.start()
    while not providers._asking:
        time.sleep(0.001)
    go_on.set()
    asked.join(5)
    loading.join(5)
    assert done == ["anthropic", "anthropic", "asked anthropic", "gemini", "openai"]
