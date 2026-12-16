import asyncio
import io
import json
from typing import Any

import httpx2

from isensei_sidecar.brain import Brain
from isensei_sidecar.keys import MemoryStore
from isensei_sidecar.methods import build_methods
from isensei_sidecar.rpc import Server
from tests.conftest import KEYS, FakeServer, recorded


def _session(brain: Brain, keys: MemoryStore, *requests: Any) -> dict[Any, Any]:
    lines = [r if isinstance(r, bytes) else json.dumps(r).encode() for r in requests]
    inp = io.BytesIO(b"\n".join(lines) + b"\n")
    out = io.BytesIO()
    asyncio.run(Server(build_methods(brain, keys)).serve(inp, out))
    replies = [json.loads(line) for line in out.getvalue().splitlines()]
    return {r["id"]: r for r in replies}


def test_protocol_errors(brain: Brain, keys: MemoryStore) -> None:
    replies = _session(
        brain,
        keys,
        {"jsonrpc": "2.0", "id": 1, "method": "system.ping"},
        {"jsonrpc": "1.0", "id": 2, "method": "system.ping"},
        {"jsonrpc": "2.0", "id": 3, "method": "system.ping", "params": [1]},
        {"jsonrpc": "2.0", "id": 4, "method": "models.ask", "params": {"roles": "picker"}},
        {"jsonrpc": "2.0", "id": 5, "method": "models.ask", "params": {"roles": ["picker"]}},
    )
    assert "version" in replies[1]["result"]
    assert replies[2]["error"]["code"] == -32600
    assert replies[3]["error"]["code"] == -32602
    assert replies[4]["error"]["code"] == -32602
    assert replies[5]["error"]["code"] == -32000
    assert replies[5]["error"]["data"]["code"] == "bad_request"


def test_parse_error_has_null_id(brain: Brain, keys: MemoryStore) -> None:
    replies = _session(brain, keys, b"{not json")
    assert replies[None]["error"]["code"] == -32700


def test_keys_set_status_delete(brain: Brain, keys: MemoryStore) -> None:
    keys.delete("gemini")
    replies = _session(
        brain,
        keys,
        {"jsonrpc": "2.0", "id": 1, "method": "keys.status"},
        {
            "jsonrpc": "2.0",
            "id": 2,
            "method": "keys.set",
            "params": {"name": "gemini", "value": "AIzaNEWKEY0000000000000000000000000000"},
        },
        {
            "jsonrpc": "2.0",
            "id": 3,
            "method": "keys.set",
            "params": {"name": "Bad Name!", "value": "x"},
        },
        {"jsonrpc": "2.0", "id": 4, "method": "keys.delete", "params": {"name": "openai"}},
    )
    assert replies[1]["result"]["gemini"] is False
    assert replies[1]["result"]["anthropic"] is True
    assert replies[2]["result"] == {}
    assert replies[3]["error"]["code"] == -32602
    assert keys.get("gemini") == "AIzaNEWKEY0000000000000000000000000000"
    assert keys.get("openai") is None


def test_keys_test_tries_a_key_without_saving_it(
    brain: Brain, keys: MemoryStore, server: FakeServer
) -> None:
    good = "sk-ant-good-000000000000000000000000000new"
    ok_status, ok_body = recorded("anthropic_messages.json")

    def answer(request: httpx2.Request) -> httpx2.Response:
        if good in request.headers.get("authorization", "") + request.headers.get("x-api-key", ""):
            return httpx2.Response(ok_status, json=ok_body)
        return httpx2.Response(
            401, json={"type": "error", "error": {"type": "authentication_error"}}
        )

    server.routes["api.anthropic.com"] = answer
    check = {"messages": [{"role": "user", "content": "Reply with OK."}], "max_tokens": 16}

    def trial(rid: int, value: str) -> dict[str, Any]:
        return {
            "jsonrpc": "2.0",
            "id": rid,
            "method": "keys.test",
            "params": {"name": "anthropic", "value": value, "roles": ["picker"], "request": check},
        }

    replies = _session(
        brain,
        keys,
        trial(1, "sk-ant-wrong-00000000000000000000000000000"),
        trial(2, good),
        {"jsonrpc": "2.0", "id": 3, "method": "keys.test", "params": {"name": "anthropic"}},
    )
    assert replies[1]["result"]["results"]["picker"]["error"]["code"] == "auth"
    assert replies[2]["result"]["results"]["picker"]["ok"] is True
    assert replies[3]["error"]["code"] == -32602
    # Neither try touched the saved key.
    assert keys.get("anthropic") == KEYS["anthropic"]
