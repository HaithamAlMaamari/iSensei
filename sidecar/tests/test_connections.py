"""Connections that stay open between questions. A server on this machine counts them."""

from __future__ import annotations

import asyncio
import json
import os
from collections.abc import AsyncIterator, Awaitable, Callable
from contextlib import asynccontextmanager
from dataclasses import dataclass, field, replace
from typing import Any

import httpx2
import pytest

from isensei_sidecar.brain import Brain
from isensei_sidecar.brain import connections as kept
from isensei_sidecar.brain.config import builtin_config
from isensei_sidecar.brain.connections import KeptClient
from isensei_sidecar.keys import MemoryStore
from isensei_sidecar.methods import build_methods
from isensei_sidecar.privacy import is_local_url
from tests.conftest import KEYS, question

ANSWERS = {
    "/v1/messages": {
        "id": "msg_1",
        "type": "message",
        "role": "assistant",
        "model": "claude",
        "content": [{"type": "text", "text": "ok"}],
        "stop_reason": "end_turn",
        "stop_sequence": None,
        "usage": {"input_tokens": 1, "output_tokens": 1},
    },
    "generateContent": {
        "candidates": [
            {"content": {"role": "model", "parts": [{"text": "ok"}]}, "finishReason": "STOP"}
        ]
    },
}


@dataclass
class Local:
    port: int = 0
    connections: int = 0
    asked: list[str] = field(default_factory=list)
    heads: list[str] = field(default_factory=list)
    hang_up_after: int = 0  # closes each connection after so many answers, without a word

    async def serve(self, reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
        self.connections += 1
        answered = 0
        try:
            while True:
                head = (await reader.readuntil(b"\r\n\r\n")).decode()
                size = next(
                    (int(h.split(":")[1]) for h in head.lower().split("\r\n") if "content-le" in h),
                    0,
                )
                await reader.readexactly(size)
                if self.hang_up_after and answered >= self.hang_up_after:
                    return  # takes the request and closes, as a stale connection looks
                path = head.split(" ")[1]
                self.asked.append(path)
                self.heads.append(head)
                found = next((a for k, a in ANSWERS.items() if k in path), None)
                body = json.dumps(found or {}).encode()
                status = "200 OK" if found else "404 Not Found"
                writer.write(
                    f"HTTP/1.1 {status}\r\nContent-Type: application/json\r\n"
                    f"Content-Length: {len(body)}\r\n\r\n".encode()
                    + body
                )
                await writer.drain()
                answered += 1
        except (asyncio.IncompleteReadError, ConnectionError):
            pass
        finally:
            writer.close()


@asynccontextmanager
async def local() -> AsyncIterator[Local]:
    here = Local()
    server = await asyncio.start_server(here.serve, "127.0.0.1", 0)
    here.port = server.sockets[0].getsockname()[1]
    try:
        yield here
    finally:
        server.close()


def brain_at(here: Local, client: KeptClient | None) -> Brain:
    """Both cloud providers, played by the server on this machine."""
    config = builtin_config()
    url = f"http://127.0.0.1:{here.port}"
    providers = {k: replace(p, base_url=url) for k, p in config.providers.items()}
    return Brain(replace(config, providers=providers), MemoryStore(KEYS), client=client)


def run(check: Callable[[Local, KeptClient], Awaitable[None]]) -> None:
    async def go() -> None:
        async with local() as here:
            client = KeptClient()
            try:
                await check(here, client)
            finally:
                await client.close_for_good()

    asyncio.run(go())


def test_the_next_question_uses_the_open_connections() -> None:
    async def check(here: Local, client: KeptClient) -> None:
        for _ in range(3):
            for o in await brain_at(here, client).ask_roles(["picker", "checker"], question()):
                assert o.error is None, o.error
        assert here.connections == 2  # one for each model
        assert len(here.asked) == 6
        # Without it, each question opens its own.
        await brain_at(here, None).ask_roles(["picker", "checker"], question())
        assert here.connections == 4

    run(check)


def test_a_connection_that_was_closed_meanwhile_is_replaced() -> None:
    async def check(here: Local, client: KeptClient) -> None:
        here.hang_up_after = 1
        for _ in range(3):
            for o in await brain_at(here, client).ask_roles(["picker", "checker"], question()):
                assert o.error is None, o.error
        assert len(here.asked) == 6  # every question answered once

    run(check)


def test_a_late_failure_is_not_asked_again(monkeypatch: pytest.MonkeyPatch) -> None:
    calls = 0

    def fail(_: httpx2.Request) -> httpx2.Response:
        nonlocal calls
        calls += 1
        raise httpx2.ReadError("gone")

    async def ask() -> None:
        with pytest.raises(httpx2.ReadError):
            await KeptClient(httpx2.MockTransport(fail)).get("https://example.org/")

    asyncio.run(ask())
    assert calls == 2
    monkeypatch.setattr(kept, "STALE_SECONDS", -1.0)
    asyncio.run(ask())
    assert calls == 3


def test_a_cookie_is_never_kept_or_sent_back() -> None:
    sent: list[str | None] = []

    def answer(request: httpx2.Request) -> httpx2.Response:
        sent.append(request.headers.get("cookie"))
        return httpx2.Response(200, headers={"Set-Cookie": "id=abc; Path=/; Max-Age=600"})

    async def ask() -> None:
        client = KeptClient(httpx2.MockTransport(answer))
        for _ in range(3):
            await client.get("https://api.example.org/v1")
        assert not list(client.cookies.jar)

    asyncio.run(ask())
    assert sent == [None, None, None]


class Seen:
    def __init__(self) -> None:
        self.requests: list[httpx2.Request] = []

    def client(self) -> KeptClient:
        return KeptClient(httpx2.MockTransport(self.answer))

    def answer(self, request: httpx2.Request) -> httpx2.Response:
        self.requests.append(request)
        if request.url.host == "api.anthropic.com":
            raise httpx2.ConnectError("no network")  # never a problem of its own
        return httpx2.Response(404)


def connect(brain: Brain) -> Any:
    async def go() -> Any:
        return await build_methods(brain, MemoryStore())["models.connect"]({})

    return asyncio.run(go())


def test_connecting_ahead_sends_no_key_and_nothing_else() -> None:
    seen = Seen()
    assert connect(Brain(builtin_config(), MemoryStore(KEYS), client=seen.client())) == {}
    assert sorted(str(r.url) for r in seen.requests) == [
        "https://api.anthropic.com/",
        "https://generativelanguage.googleapis.com/",
    ]
    for r in seen.requests:
        assert r.method == "GET"
        assert r.content == b""
        assert not {"authorization", "x-api-key", "x-goog-api-key"} & set(r.headers)


def test_only_a_provider_a_question_could_call_is_connected_to() -> None:
    config = builtin_config()
    seen = Seen()
    connect(Brain(config, MemoryStore({"gemini": "k"}), client=seen.client()))
    assert [r.url.host for r in seen.requests] == ["generativelanguage.googleapis.com"]
    seen = Seen()
    connect(Brain(replace(config, local_only=True), MemoryStore(KEYS), client=seen.client()))
    connect(Brain(config, MemoryStore(), client=seen.client()))
    here = {k: replace(p, base_url="http://localhost:1/v1") for k, p in config.providers.items()}
    connect(Brain(replace(config, providers=here), MemoryStore(KEYS), client=seen.client()))
    connect(Brain(config, MemoryStore(KEYS)))  # keeps no connections
    assert seen.requests == []


@pytest.fixture
def no_proxy_set(monkeypatch: pytest.MonkeyPatch) -> None:
    """Whatever proxy the machine running the tests has."""
    for name in [n for n in os.environ if n.lower().endswith("_proxy")]:
        monkeypatch.delenv(name)


@pytest.mark.usefixtures("no_proxy_set")
@pytest.mark.parametrize("kept_open", [True, False])
@pytest.mark.parametrize("host", ["127.0.0.1", "localhost"])
def test_a_local_question_goes_around_the_system_proxy(
    monkeypatch: pytest.MonkeyPatch, host: str, kept_open: bool
) -> None:
    async def go() -> None:
        async with local() as proxy, local() as here:
            monkeypatch.setenv("HTTP_PROXY", f"http://127.0.0.1:{proxy.port}")
            client = KeptClient() if kept_open else None
            for url, asked in ((f"http://{host}:{here.port}", here), ("http://ai.test", proxy)):
                brain = brain_at(here, client)
                providers = {k: replace(p, base_url=url) for k, p in brain.config.providers.items()}
                brain.config = replace(brain.config, providers=providers)
                seen = len(proxy.asked)
                for o in await brain.ask_roles(["picker", "checker"], question()):
                    assert o.error is None, o.error
                assert len(asked.asked) == 2
                assert (len(proxy.asked) > seen) is (asked is proxy)
            if client is not None:
                await client.close_for_good()

    asyncio.run(go())


@pytest.mark.usefixtures("no_proxy_set")
def test_every_address_that_counts_as_local_goes_around_the_proxy(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv("ALL_PROXY", "http://127.0.0.1:9")
    client = KeptClient()
    straight = client._transport
    for url in ("http://[::1]:11434/v1", "http://127.0.0.2:1/", "https://LOCALHOST/v1"):
        assert is_local_url(url)
        assert client._transport_for_url(httpx2.URL(url)) is straight
    for url in ("https://localhost.example.com/", "https://api.anthropic.com/"):
        assert client._transport_for_url(httpx2.URL(url)) is not straight
