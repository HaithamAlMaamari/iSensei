"""WP7 privacy gate, sidecar side: secrets never reach a model, local-only means
local only, and nothing (least of all a screenshot) is written to disk."""

from __future__ import annotations

import asyncio
import json
import logging
import re
import tempfile
from dataclasses import replace
from pathlib import Path

import httpx2
import pytest

from isensei_sidecar.brain import Brain, ChatRequest, ImagePart, Message, TextPart
from isensei_sidecar.brain.config import RoleConfig, builtin_config, parse_config
from isensei_sidecar.brain.types import AdapterError
from isensei_sidecar.keys import MemoryStore
from isensei_sidecar.privacy import find, is_local_url, scrub, scrub_request
from isensei_sidecar.redact import setup_logging
from tests.conftest import KEYS, PNG_1PX, FakeServer

ROOT = Path(__file__).resolve().parents[2]
VECTORS = ROOT / "src-tauri" / "src" / "privacy" / "vectors.json"
SRC = Path(__file__).resolve().parents[1] / "src" / "isensei_sidecar"


# ---- Detection matches the Rust core exactly. ----


def test_shared_cases_match_the_core() -> None:
    cases = json.loads(VECTORS.read_text(encoding="utf-8"))["cases"]
    assert len(cases) >= 30
    for case in cases:
        assert scrub(case["text"])[0] == case["scrubbed"], case["text"]


def test_kinds() -> None:
    assert [f.kind for f in find("4111 1111 1111 1111 and a@b.co")] == ["card", "email"]
    assert scrub("PIN: 1234")[1] == ["password"]


# ---- Secrets in text never reach a model. ----


def _card_question() -> ChatRequest:
    return ChatRequest(
        system="Boxes: [3] Edit 'Notes' value 'card 4111 1111 1111 1111'",
        messages=(
            Message(
                role="user",
                parts=(ImagePart(PNG_1PX), TextPart("My card is 4111-1111-1111-1111, where?")),
            ),
        ),
    )


def test_scrub_request_keeps_images_and_hides_text() -> None:
    req, changed = scrub_request(_card_question())
    assert changed == 2
    assert req.system == "Boxes: [3] Edit 'Notes' value 'card [hidden card number]'"
    image, text = req.messages[0].parts
    assert image == ImagePart(PNG_1PX)
    assert text == TextPart("My card is [hidden card number], where?")
    plain = ChatRequest(messages=(Message("user", (TextPart("Where is Bold?"),)),))
    assert scrub_request(plain) == (plain, 0)
    marked = ChatRequest(
        messages=(Message("user", (TextPart("card 4111-1111-1111-1111", cache=True),)),)
    )
    assert scrub_request(marked)[0].messages[0].parts[0].cache  # cache points survive the scrub


def test_card_number_never_sent_to_a_provider(brain: Brain, server: FakeServer) -> None:
    server.serve("api.anthropic.com", "anthropic_messages.json")
    asyncio.run(brain.ask("picker", _card_question()))
    wire = server.request("api.anthropic.com").content.decode()
    assert "4111" not in wire
    assert "[hidden card number]" in wire


# ---- Local-only mode. ----


@pytest.mark.parametrize(
    ("url", "local"),
    [
        ("http://localhost:11434/v1", True),
        ("http://127.0.0.1:1234/v1", True),
        ("http://127.5.0.1/v1", True),
        ("http://[::1]:8080/v1", True),
        ("https://localhost/v1", True),
        ("http://localhost.example.com/v1", False),
        ("http://127.0.0.1.nip.io/v1", False),
        ("http://localhost@evil.example/v1", False),
        ("https://api.anthropic.com/v1", False),
        ("http://10.0.0.5:11434/v1", False),
        ("http://192.168.1.20/v1", False),
        ("http://localhost:notaport/v1", False),
        ("file:///etc/passwd", False),
        (None, False),
    ],
)
def test_is_local_url(url: str | None, local: bool) -> None:
    assert is_local_url(url) is local


def test_lookalike_localhost_is_not_allowed_over_plain_http() -> None:
    data = {"providers": {"x": {"kind": "openai", "base_url": "http://localhost.evil.example/v1"}}}
    with pytest.raises(AdapterError) as err:
        parse_config(data, "test")
    assert "plain http" in err.value.message


def _local_only_brain(server: FakeServer) -> Brain:
    config = replace(builtin_config(), local_only=True)
    roles = dict(config.roles)
    roles["local"] = RoleConfig("local", provider="ollama", model="qwen3.8:27b")
    return Brain(
        replace(config, roles=roles),
        MemoryStore(KEYS),
        transport=httpx2.MockTransport(server.handler),
    )


def test_local_only_never_calls_a_cloud_model(server: FakeServer) -> None:
    for host in ("api.anthropic.com", "generativelanguage.googleapis.com", "api.hcompany.ai"):
        server.serve(host, "openai_chat.json")
    server.serve("localhost", "openai_chat.json")
    brain = _local_only_brain(server)

    outcomes = asyncio.run(brain.ask_roles(["picker", "checker", "grounder", "local"], _q()))
    by_role = {o.role: o for o in outcomes}
    for role in ("picker", "checker", "grounder"):
        error = by_role[role].error
        assert error is not None and error.code == "local_only", role
    assert by_role["local"].result is not None
    assert {r.url.host for r in server.seen} == {"localhost"}, "only the local server was called"


def test_local_only_from_config_file_and_environment(monkeypatch: pytest.MonkeyPatch) -> None:
    base = {
        "providers": {"o": {"kind": "openai", "base_url": "http://localhost:11434/v1"}},
        "roles": {"picker": {"provider": "o", "model": "m"}},
    }
    monkeypatch.delenv("ISENSEI_LOCAL_ONLY", raising=False)
    assert parse_config(base, "t").local_only is False
    assert parse_config({**base, "privacy": {"local_only": True}}, "t").local_only is True
    assert parse_config(base, "t").summary()["local_only"] is False
    with pytest.raises(AdapterError):
        parse_config({**base, "privacy": {"local_only": "yes"}}, "t")
    with pytest.raises(AdapterError):
        parse_config({**base, "privacy": {"cloud_ok": True}}, "t")

    monkeypatch.setenv("ISENSEI_LOCAL_ONLY", "1")
    assert parse_config(base, "t").local_only is True
    # The environment can turn it on but never off.
    monkeypatch.setenv("ISENSEI_LOCAL_ONLY", "0")
    assert parse_config({**base, "privacy": {"local_only": True}}, "t").local_only is True


# ---- Nothing is written to disk; images are never logged. ----


def _q() -> ChatRequest:
    return ChatRequest(
        messages=(Message("user", (ImagePart(PNG_1PX), TextPart("Where is Bold?"))),),
    )


def _files(*dirs: Path) -> list[Path]:
    return [p for d in dirs for p in d.rglob("*")]


def test_asking_with_a_screenshot_writes_no_files(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    server: FakeServer,
    capsys: pytest.CaptureFixture[str],
) -> None:
    dirs = {name: tmp_path / name for name in ("cwd", "tmp", "home", "appdata", "local")}
    for d in dirs.values():
        d.mkdir()
    monkeypatch.chdir(dirs["cwd"])
    for var in ("TMP", "TEMP", "TMPDIR"):
        monkeypatch.setenv(var, str(dirs["tmp"]))
    monkeypatch.setenv("HOME", str(dirs["home"]))
    monkeypatch.setenv("USERPROFILE", str(dirs["home"]))
    monkeypatch.setenv("APPDATA", str(dirs["appdata"]))
    monkeypatch.setenv("LOCALAPPDATA", str(dirs["local"]))
    monkeypatch.setattr(tempfile, "tempdir", None)  # re-read TMP
    root = logging.getLogger()
    saved = (root.handlers[:], root.level)
    setup_logging(logging.DEBUG)  # the sidecar's own setup, at its chattiest

    server.serve("api.anthropic.com", "anthropic_messages.json")
    server.serve("generativelanguage.googleapis.com", "gemini_generate.json")
    brain = Brain(
        builtin_config(), MemoryStore(KEYS), transport=httpx2.MockTransport(server.handler)
    )
    try:
        asyncio.run(brain.ask_roles(["picker", "checker"], _q()))
        logging.getLogger("test").info("blob %s", "A" * 300)
    finally:
        root.handlers[:], level = saved
        root.setLevel(level)

    assert server.seen, "the request went out"
    assert _files(*dirs.values()) == []
    logs = capsys.readouterr().err
    assert "role=picker" in logs, "logging was on"
    assert PNG_1PX[:24] not in logs, "a screenshot reached the logs"
    assert "Where is Bold?" not in logs, "SDK debug logs echo requests"
    assert "blob [image data]" in logs


# Python calls that write files or the clipboard. Built from pieces so this file
# does not match itself.
_WRITES = [
    re.compile(p)
    for p in (
        r"open\([^)]*['\"][wax+]",
        r"\.write_(bytes|text)\(",
        r"\.save\(",
        "tempfile" + r"\.",
        r"shutil\.(copy|move)",
        r"os\.(rename|replace)\(",
        "Named" + "TemporaryFile",
        "clip" + "board",
        "pyper" + "clip",
    )
]
# Allowed writers, each reviewed: the keychain (via `keyring`) stores keys, not files.
# The models config writer (settings screen) holds model names only, never keys or images.
# The models config (settings screen) and a lesson the teacher chose to record.
_ALLOWED: set[str] = {"brain/save.py", "lessons/record.py"}


def test_sidecar_code_never_writes_files() -> None:
    hits = []
    files = list(SRC.rglob("*.py"))
    assert len(files) > 5
    for f in files:
        rel = f.relative_to(SRC).as_posix()
        if rel in _ALLOWED:
            continue
        for n, line in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            code = line.split("#", 1)[0]
            if any(p.search(code) for p in _WRITES):
                hits.append(f"{rel}:{n}: {line.strip()}")
    assert not hits, (
        "sidecar code must not write files (screenshots stay in memory):\n" + "\n".join(hits)
    )


def test_env_var_name_is_documented() -> None:
    readme = (SRC.parents[1] / "README.md").read_text(encoding="utf-8")
    assert "ISENSEI_LOCAL_ONLY" in readme
    assert "local_only" in readme
