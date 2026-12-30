import asyncio
import io
import json
import threading
import time
from typing import Any

import httpx2
import pytest

from isensei_sidecar import rpc
from isensei_sidecar.brain import Brain
from isensei_sidecar.keys import MemoryStore
from isensei_sidecar.methods import build_methods
from isensei_sidecar.rpc import Server
from tests.conftest import KEYS, FakeServer, recorded, talk


def _session(brain: Brain, keys: MemoryStore, *requests: Any) -> dict[Any, Any]:
    lines = [r if isinstance(r, bytes) else json.dumps(r).encode() for r in requests]
    replies = [json.loads(line) for line in talk(build_methods(brain, keys), *lines).splitlines()]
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


def test_a_big_screen_fits_and_a_bigger_line_is_refused_by_id(
    brain: Brain, keys: MemoryStore, monkeypatch: pytest.MonkeyPatch
) -> None:
    for width, height in ((5120, 2880), (6016, 3384), (7680, 4320)):
        pixels = width * height * 4
        assert pixels * 4 // 3 + 8_000_000 < rpc.MAX_LINE_BYTES  # and room for the controls
    monkeypatch.setattr(rpc, "MAX_LINE_BYTES", 1000)
    ping = b'{"id":8,"jsonrpc":"2.0","method":"system.ping","params":{}}'
    picture = b"A" * 3000
    replies = _session(
        brain,
        keys,
        # The app's own order: the id comes first.
        b'{"id":7,"jsonrpc":"2.0","method":"point.ask","params":{"bgra":"' + picture + b'"}}',
        ping,
        # An id among the params isn't the request's.
        b'{"jsonrpc":"2.0","method":"point.ask","params":{"id":5,"bgra":"' + picture + b'"}}',
    )
    assert set(replies) == {7, 8, None}
    assert replies[7]["error"]["message"] == "request too large"
    assert "version" in replies[8]["result"]


def test_when_the_app_quits_the_question_is_dropped() -> None:
    asked = threading.Event()
    dropped: list[bool] = []

    async def slow(_: dict[str, Any]) -> None:
        asked.set()
        try:
            await asyncio.sleep(30)
        except asyncio.CancelledError:
            dropped.append(True)
            raise

    class Stdin(io.BytesIO):
        def readline(self, size: int | None = -1, /) -> bytes:
            return super().readline(size) or (asked.wait(5) and b"") or b""

    out = io.BytesIO()
    started = time.monotonic()
    line = b'{"jsonrpc":"2.0","id":1,"method":"slow"}\n'
    asyncio.run(Server({"slow": slow}).serve(Stdin(line), out))
    assert time.monotonic() - started < 5
    assert dropped == [True] and out.getvalue() == b""


def test_quitting_is_noticed_while_the_server_is_busy() -> None:
    closed = threading.Event()
    noticed: list[bool] = []

    async def busy(_: dict[str, Any]) -> None:
        noticed.append(closed.wait(10))  # holds up everything else, like drawing does

    line = b'{"jsonrpc":"2.0","id":1,"method":"busy"}\n'
    server = Server({"busy": busy}, on_closed=closed.set)
    asyncio.run(server.serve(io.BytesIO(line), io.BytesIO()))
    assert noticed == [True]
