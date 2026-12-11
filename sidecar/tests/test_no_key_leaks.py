"""A key must never reach a log line or a JSON-RPC reply, even when a provider echoes it."""

import asyncio
import io
import json
import logging

import pytest

from isensei_sidecar.brain import Brain
from isensei_sidecar.keys import MemoryStore
from isensei_sidecar.methods import build_methods
from isensei_sidecar.redact import MASK, redact, setup_logging
from isensei_sidecar.rpc import Server
from tests.conftest import KEYS, FakeServer

NEW_KEY = "sk-ant-brand-new-key-1234567890abcdef"


def test_keys_never_leak(
    brain: Brain, keys: MemoryStore, server: FakeServer, capsys: pytest.CaptureFixture[str]
) -> None:
    # Every provider rejects the key and echoes it back in the error body.
    for host, name in [("api.anthropic.com", "anthropic"), ("api.hcompany.ai", "hcompany")]:
        server.serve(host, "error_401.json", KEY=KEYS[name])
    setup_logging(logging.DEBUG)  # loudest logging, SDK debug logs included
    try:
        requests = [
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "keys.set",
                "params": {"name": "anthropic", "value": NEW_KEY},
            },
            {
                "jsonrpc": "2.0",
                "id": 2,
                "method": "models.ask",
                "params": {
                    "roles": ["picker", "grounder"],
                    "request": {"messages": [{"role": "user", "content": "hi"}]},
                },
            },
        ]
        server.serve("api.anthropic.com", "error_401.json", KEY=NEW_KEY)
        inp = io.BytesIO(b"".join(json.dumps(r).encode() + b"\n" for r in requests))
        out = io.BytesIO()
        asyncio.run(Server(build_methods(brain, keys)).serve(inp, out))
    finally:
        logging.getLogger().handlers.clear()

    replies = out.getvalue().decode("utf-8")
    logs = capsys.readouterr().err
    results = json.loads(replies.splitlines()[-1])["result"]["results"]
    assert results["picker"]["error"]["code"] == "auth"
    assert results["grounder"]["error"]["code"] == "auth"
    assert MASK in replies  # the echoed key was there, and was masked
    assert "HTTP Request" in logs  # proves debug logging really ran
    for secret in [*KEYS.values(), NEW_KEY]:
        assert secret not in replies
        assert secret not in logs


def test_key_shapes_masked_even_if_unknown() -> None:
    text = "key sk-abcdefghijklmnop1234 and AIzaSyA000000000000000000000000000000 end"
    assert redact(text) == f"key {MASK} and {MASK} end"
    assert redact("Authorization: Bearer abcdefghijklmnop") == f"Authorization: Bearer {MASK}"
    assert redact('{"api_key": "abcdefgh12345"}') == '{"api_key": "' + MASK + '"}'
