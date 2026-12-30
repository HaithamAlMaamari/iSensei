"""A key must never reach a log line or a JSON-RPC reply, even when a provider echoes it."""

import json
import logging
from typing import Any

import pytest

from isensei_sidecar.brain import Brain
from isensei_sidecar.keys import MemoryStore
from isensei_sidecar.methods import build_methods
from isensei_sidecar.redact import MASK, forget_secret, redact, register_secret, setup_logging
from tests.conftest import KEYS, FakeServer, talk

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
        lines = [json.dumps(r).encode() for r in requests]
        replies = talk(build_methods(brain, keys), *lines).decode("utf-8")
    finally:
        logging.getLogger().handlers.clear()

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


@pytest.mark.parametrize(
    "text",
    [
        'Type "api_key=YOUR_API_KEY" and press Enter.',
        'اكتب «X-API-Key: your-key-here» ثم "Bearer abcdefghijklmnop"',
        'Add "apikey: 12345678\\n" to C:\\keys\\new.txt',
        '{"api_key":"abcdefgh12345"}',
    ],
)
def test_an_answer_about_keys_is_still_json(text: str) -> None:
    async def answer(_: dict[str, Any]) -> dict[str, Any]:
        return {"explanation": text, "rounds": [{"picks": [{"box": 7, "ok": True}]}]}

    line = talk({"point.ask": answer}, b'{"jsonrpc":"2.0","id":1,"method":"point.ask"}')
    result = json.loads(line)["result"]
    assert result["explanation"] == redact(text) and MASK in result["explanation"]
    assert result["rounds"] == [{"picks": [{"box": 7, "ok": True}]}]


def test_a_key_is_masked_wherever_it_is_in_a_reply() -> None:
    key = 'odd"key\\with-0000-quotes'  # written differently in JSON than it is
    register_secret(key)

    async def answer(_: dict[str, Any]) -> dict[str, Any]:
        return {"list": [{"text": f"it is {key}."}], key: 1, "api_key": "unknown-0000"}

    try:
        line = talk({"x": answer}, b'{"jsonrpc":"2.0","id":1,"method":"x"}')
    finally:
        forget_secret(key)
    result = json.loads(line)["result"]
    assert result == {"list": [{"text": f"it is {MASK}."}], MASK: 1, "api_key": MASK}
