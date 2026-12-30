"""The real sidecar process, driven over stdio like the Tauri core drives it."""

import json
import os
import socket
import subprocess
import sys
import time
import tomllib
from pathlib import Path

import pytest

from isensei_sidecar import __version__
from isensei_sidecar.__main__ import main


def test_version_flag(capsys: pytest.CaptureFixture[str]) -> None:
    assert main(["--version"]) == 0
    assert capsys.readouterr().out.strip() == f"isensei-sidecar {__version__}"


def start(folder: Path, port: int, models: bytes | None = None) -> subprocess.Popen[bytes]:
    """The sidecar with only a local provider at ``port``: no keychain, no network."""
    config = folder / "models.toml"
    text = (
        f'[providers.local]\nkind = "openai"\nbase_url = "http://127.0.0.1:{port}/v1"\n'
        'timeout_s = 30\n[roles.picker]\nprovider = "local"\nmodel = "tiny"\n'
    )
    config.write_bytes(text.encode() if models is None else models)
    env = {**os.environ, "ISENSEI_MODELS_CONFIG": str(config), "PYTHONUTF8": "1"}
    return subprocess.Popen(  # noqa: S603
        [sys.executable, "-m", "isensei_sidecar"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env=env,
    )


def test_stdio_session(tmp_path: Path) -> None:
    requests = [
        {"jsonrpc": "2.0", "id": 1, "method": "system.ping"},
        {"jsonrpc": "2.0", "id": 2, "method": "models.config"},
        {
            "jsonrpc": "2.0",
            "id": 3,
            "method": "models.ask",
            "params": {
                "roles": ["picker"],
                "request": {"messages": [{"role": "user", "content": "أين زر الحفظ؟"}]},
            },
        },
        {"jsonrpc": "2.0", "id": 4, "method": "no.such.method"},
        {"jsonrpc": "2.0", "method": "system.ping"},  # notification: no reply
    ]
    stdin = "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in requests)
    proc = start(tmp_path, 9)  # a port nothing listens on
    assert proc.stdin and proc.stdout
    proc.stdin.write(stdin.encode("utf-8"))
    proc.stdin.flush()
    replies = {r["id"]: r for r in (json.loads(proc.stdout.readline()) for _ in range(4))}
    rest, logs = proc.communicate(timeout=60)  # closes stdin
    assert proc.returncode == 0 and rest == b""
    assert set(replies) == {1, 2, 3, 4}
    assert replies[1]["result"] == {"version": __version__}
    assert replies[2]["result"]["roles"]["picker"]["model"] == "tiny"
    picker = replies[3]["result"]["results"]["picker"]
    assert picker["ok"] is False and picker["error"]["code"] in ("local_down", "timeout")
    assert replies[4]["error"]["code"] == -32601
    # stdout is protocol only; logs go to stderr.
    assert b"ready (stdio)" in logs


def test_it_stops_soon_after_the_app_quits(tmp_path: Path) -> None:
    """Even while a model is still answering."""
    ask = {
        "jsonrpc": "2.0",
        "id": 1,
        "method": "models.ask",
        "params": {
            "roles": ["picker"],
            "request": {"messages": [{"role": "user", "content": "hi"}]},
        },
    }
    with socket.create_server(("127.0.0.1", 0)) as model:
        model.settimeout(60)
        proc = start(tmp_path, model.getsockname()[1])
        assert proc.stdin
        proc.stdin.write(json.dumps(ask).encode() + b"\n")
        proc.stdin.flush()
        with model.accept()[0] as question:
            assert question.recv(100).startswith(b"POST /v1/chat/completions")
            quit_at = time.monotonic()
            out, _ = proc.communicate(timeout=60)
            assert time.monotonic() - quit_at < 5
    assert proc.returncode == 0 and out == b""


def test_it_starts_with_a_settings_file_in_another_encoding(tmp_path: Path) -> None:
    proc = start(tmp_path, 9, "# نماذج\n[privacy]\nlocal_only = true\n".encode("utf-16"))
    out, _ = proc.communicate(b'{"jsonrpc":"2.0","id":1,"method":"models.config"}\n', timeout=60)
    source = json.loads(out)["result"]["source"]
    assert source.startswith("invalid: ") and source.endswith("not saved as UTF-8")


def test_version_matches_pyproject() -> None:
    pyproject = Path(__file__).resolve().parents[1] / "pyproject.toml"
    assert tomllib.loads(pyproject.read_text(encoding="utf-8"))["project"]["version"] == __version__
