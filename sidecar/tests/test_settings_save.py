"""The settings screen saves model roles to the user's models file (WP9)."""

import asyncio
import io
import json
import tomllib
from pathlib import Path
from typing import Any

import pytest

from isensei_sidecar.brain import AdapterError, Brain
from isensei_sidecar.brain.config import (
    builtin_config,
    load_config,
    parse_config,
    to_toml,
    with_changes,
)
from isensei_sidecar.keys import MemoryStore
from isensei_sidecar.methods import build_methods
from isensei_sidecar.rpc import Server


def test_toml_round_trip_keeps_everything() -> None:
    config = builtin_config()
    again = parse_config(tomllib.loads(to_toml(config)), "built-in defaults")
    assert again == config


def test_odd_names_and_text_round_trip() -> None:
    data = {
        "providers": {"my local": {"kind": "openai", "base_url": "http://127.0.0.1:8080/v1"}},
        "roles": {"picker": {"provider": "my local", "model": 'qwen "3.8"\\27b', "temperature": 0}},
    }
    config = parse_config(data, "x")
    assert parse_config(tomllib.loads(to_toml(config)), "x") == config


def test_changes_keep_other_role_settings() -> None:
    config = with_changes(
        builtin_config(),
        {"checker": {"provider": "openai", "model": " gpt-6-astra "}, "picker": {"effort": ""}},
        local_only=None,
    )
    checker, provider = config.role("checker")
    assert (checker.model, provider.kind, checker.max_tokens) == ("gpt-6-astra", "openai", 4096)
    assert config.role("picker")[0].effort is None
    assert config.role("picker")[0].model == "claude-opus-5-5"


@pytest.mark.parametrize(
    ("roles", "message"),
    [
        ({"picker": {"provider": "nope"}}, "not a configured provider"),
        ({"picker": {"model": ""}}, "model must be"),
        ({"picker": {"effort": "huge"}}, "effort must be"),
        ({"picker": {"api_key": "sk-x"}}, "unknown field"),
        ({"newrole": {"model": "x"}}, "not a configured provider"),
    ],
)
def test_bad_changes_are_refused(roles: dict[str, Any], message: str) -> None:
    with pytest.raises(AdapterError) as info:
        with_changes(builtin_config(), roles, None)
    assert message in info.value.message


def _rpc(brain: Brain, path: Path, *requests: dict[str, Any]) -> dict[Any, Any]:
    inp = io.BytesIO(b"\n".join(json.dumps(r).encode() for r in requests) + b"\n")
    out = io.BytesIO()
    methods = build_methods(brain, MemoryStore(), save_path=lambda: path)
    asyncio.run(Server(methods).serve(inp, out))
    return {r["id"]: r for r in map(json.loads, out.getvalue().splitlines())}


def test_models_save_writes_the_file_and_switches(tmp_path: Path) -> None:
    path = tmp_path / "iSensei" / "models.toml"
    brain = Brain(builtin_config(), MemoryStore())
    replies = _rpc(
        brain,
        path,
        {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "models.save",
            "params": {
                "roles": {"checker": {"provider": "openai", "model": "gpt-6-astra"}},
                "local_only": False,
            },
        },
        {"jsonrpc": "2.0", "id": 2, "method": "models.save", "params": {"roles": []}},
        {
            "jsonrpc": "2.0",
            "id": 3,
            "method": "models.save",
            "params": {"roles": {"picker": {"provider": "nope"}}},
        },
    )
    result = replies[1]["result"]
    assert result["roles"]["checker"] == {
        "provider": "openai",
        "model": "gpt-6-astra",
        "effort": None,
    }
    assert result["source"] == str(path)
    assert load_config(path).role("checker")[0].model == "gpt-6-astra"
    assert brain.config.role("checker")[0].model == "gpt-6-astra"
    assert "key =" in path.read_text(encoding="utf-8")  # key names only
    assert replies[2]["error"]["code"] == -32602
    assert replies[3]["error"]["data"]["code"] == "config"
    assert brain.config.role("picker")[0].provider == "anthropic"  # unchanged after a refusal


def test_models_save_refuses_over_a_broken_file(tmp_path: Path) -> None:
    brain = Brain(builtin_config(), MemoryStore())
    brain.config = brain.config.__class__(providers={}, roles={}, source="invalid: oops")
    replies = _rpc(
        brain,
        tmp_path / "models.toml",
        {"jsonrpc": "2.0", "id": 1, "method": "models.save", "params": {"roles": {}}},
    )
    assert "fix or remove" in replies[1]["error"]["message"]
    assert not (tmp_path / "models.toml").exists()
