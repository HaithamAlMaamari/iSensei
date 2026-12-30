"""Shared test helpers: a fake HTTP transport that serves recorded responses."""

from __future__ import annotations

import asyncio
import io
import json
import threading
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import httpx2
import pytest

from isensei_sidecar.brain import Brain, ChatRequest, ImagePart, Message, TextPart
from isensei_sidecar.brain.config import builtin_config
from isensei_sidecar.keys import MemoryStore
from isensei_sidecar.rpc import Handler, Server

RECORDED = Path(__file__).parent / "recorded"

# A 1x1 PNG.
PNG_1PX = (
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAE"
    "hQGAhKmMIQAAAABJRU5ErkJggg=="
)

KEYS = {
    "anthropic": "sk-ant-test-0000000000000000000000anthropic",
    "gemini": "AIzaTEST000000000000000000000000000gemini",
    "openai": "sk-test-00000000000000000000openai",
    "hcompany": "hc-test-0000000000000000hcompany",
}


def recorded(name: str, **subs: str) -> tuple[int, dict[str, Any]]:
    text = (RECORDED / name).read_text(encoding="utf-8")
    for key, value in subs.items():
        text = text.replace("{" + key + "}", value)
    data = json.loads(text)
    return data["status"], data["body"]


@dataclass
class FakeServer:
    """Routes requests by host to a recorded response and remembers what was sent."""

    routes: dict[str, Callable[[httpx2.Request], httpx2.Response]] = field(default_factory=dict)
    seen: list[httpx2.Request] = field(default_factory=list)

    def serve(self, host: str, file: str, **subs: str) -> None:
        status, body = recorded(file, **subs)
        self.routes[host] = lambda _req: httpx2.Response(status, json=body)

    def fail(self, host: str, exc: Exception) -> None:
        def raise_(_req: httpx2.Request) -> httpx2.Response:
            raise exc

        self.routes[host] = raise_

    def handler(self, request: httpx2.Request) -> httpx2.Response:
        self.seen.append(request)
        route = self.routes.get(request.url.host)
        if route is None:
            return httpx2.Response(404, json={"error": f"no recording for {request.url.host}"})
        return route(request)

    def body(self, host: str) -> dict[str, Any]:
        for request in self.seen:
            if request.url.host == host:
                data: dict[str, Any] = json.loads(request.content)
                return data
        raise AssertionError(f"nothing sent to {host}")

    def request(self, host: str) -> httpx2.Request:
        return next(r for r in self.seen if r.url.host == host)


@pytest.fixture
def server() -> FakeServer:
    return FakeServer()


@pytest.fixture
def keys() -> MemoryStore:
    return MemoryStore(KEYS)


@pytest.fixture
def brain(server: FakeServer, keys: MemoryStore) -> Brain:
    return Brain(builtin_config(), keys, transport=httpx2.MockTransport(server.handler))


def talk(methods: dict[str, Handler], *lines: bytes) -> bytes:
    """What the server writes to stdout for these request lines. Like the app, it keeps
    stdin open until every line has its reply."""
    replied = threading.Semaphore(0)

    class Stdin(io.BytesIO):
        def readline(self, size: int | None = -1, /) -> bytes:
            line = super().readline(size)
            for _ in lines if not line else ():
                assert replied.acquire(timeout=30), "a request got no reply"
            return line

    class Stdout(io.BytesIO):
        def flush(self) -> None:
            replied.release()

    out = Stdout()
    asyncio.run(Server(methods).serve(Stdin(b"\n".join(lines) + b"\n"), out))
    return out.getvalue()


def question(text: str = "Where is the Bold button?", schema: bool = False) -> ChatRequest:
    return ChatRequest(
        system="You point at one numbered box or say none.",
        messages=(Message(role="user", parts=(ImagePart(PNG_1PX), TextPart(text))),),
        json_schema={"type": "object", "properties": {"box": {"type": ["integer", "null"]}}}
        if schema
        else None,
    )
