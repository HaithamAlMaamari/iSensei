"""Failures come back as clear error codes, and one failing role never hides another."""

import asyncio
from dataclasses import replace

import httpx2
import pytest

from isensei_sidecar.brain import AdapterError, Brain
from isensei_sidecar.brain.config import RoleConfig
from isensei_sidecar.keys import MemoryStore
from tests.conftest import KEYS, FakeServer, question

ANTHROPIC = "api.anthropic.com"
GEMINI = "generativelanguage.googleapis.com"


def _code(brain: Brain, role: str) -> str:
    with pytest.raises(AdapterError) as info:
        asyncio.run(brain.ask(role, question()))
    return info.value.code


def test_missing_key(brain: Brain, keys: MemoryStore) -> None:
    keys.delete("anthropic")
    assert _code(brain, "picker") == "no_key"


def test_unknown_role(brain: Brain) -> None:
    assert _code(brain, "teacher") == "config"


def test_bad_key_is_auth_error(brain: Brain, server: FakeServer) -> None:
    server.serve(ANTHROPIC, "error_401.json", KEY=KEYS["anthropic"])
    assert _code(brain, "picker") == "auth"


def test_rate_limit(brain: Brain, server: FakeServer) -> None:
    server.routes[GEMINI] = lambda _r: httpx2.Response(
        429, json={"error": {"code": 429, "message": "quota", "status": "RESOURCE_EXHAUSTED"}}
    )
    assert _code(brain, "checker") == "rate_limit"


def test_refusal(brain: Brain, server: FakeServer) -> None:
    server.serve(ANTHROPIC, "anthropic_refusal.json")
    assert _code(brain, "picker") == "refused"


def test_gemini_safety_block(brain: Brain, server: FakeServer) -> None:
    server.routes[GEMINI] = lambda _r: httpx2.Response(
        200,
        json={"candidates": [{"finishReason": "SAFETY", "index": 0}], "modelVersion": "x"},
    )
    assert _code(brain, "checker") == "refused"


def test_local_server_not_running(brain: Brain, server: FakeServer) -> None:
    server.fail("localhost", httpx2.ConnectError("connection refused"))
    roles = dict(brain.config.roles)
    roles["picker"] = RoleConfig("picker", provider="ollama", model="qwen3.8:27b")
    brain.config = replace(brain.config, roles=roles)
    with pytest.raises(AdapterError) as info:
        asyncio.run(brain.ask("picker", question()))
    assert info.value.code == "unavailable"
    assert "local model server" in info.value.message


def test_one_role_fails_others_still_answer(brain: Brain, server: FakeServer) -> None:
    server.serve(ANTHROPIC, "anthropic_messages.json")
    server.routes[GEMINI] = lambda _r: httpx2.Response(
        503, json={"error": {"code": 503, "message": "overloaded", "status": "UNAVAILABLE"}}
    )
    picker, checker = asyncio.run(brain.ask_roles(["picker", "checker"], question()))
    assert picker.result is not None
    assert checker.error is not None and checker.error.code == "unavailable"
    assert checker.to_json()["ok"] is False


def test_role_list_is_checked(brain: Brain) -> None:
    for roles in ([], ["picker", "picker"], ["a", "b", "c", "d", "e"]):
        with pytest.raises(AdapterError):
            asyncio.run(brain.ask_roles(roles, question()))
