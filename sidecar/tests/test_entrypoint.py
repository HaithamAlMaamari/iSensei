"""The real sidecar process, driven over stdio like the Tauri core drives it."""

import json
import os
import subprocess
import sys
import tomllib
from pathlib import Path

import pytest

from isensei_sidecar import __version__
from isensei_sidecar.__main__ import main


def test_version_flag(capsys: pytest.CaptureFixture[str]) -> None:
    assert main(["--version"]) == 0
    assert capsys.readouterr().out.strip() == f"isensei-sidecar {__version__}"


def test_stdio_session(tmp_path: Path) -> None:
    # Only a local provider, pointed at a port nothing listens on: no keychain, no network.
    config = tmp_path / "models.toml"
    config.write_text(
        '[providers.local]\nkind = "openai"\nbase_url = "http://127.0.0.1:9/v1"\n'
        'timeout_s = 5\n[roles.picker]\nprovider = "local"\nmodel = "tiny"\n',
        encoding="utf-8",
    )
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
    env = {**os.environ, "ISENSEI_MODELS_CONFIG": str(config), "PYTHONUTF8": "1"}
    proc = subprocess.run(  # noqa: S603
        [sys.executable, "-m", "isensei_sidecar"],
        input=stdin.encode("utf-8"),
        capture_output=True,
        env=env,
        timeout=60,
        check=True,
    )
    replies = {r["id"]: r for r in map(json.loads, proc.stdout.decode("utf-8").splitlines())}
    assert set(replies) == {1, 2, 3, 4}
    assert replies[1]["result"] == {"version": __version__}
    assert replies[2]["result"]["roles"]["picker"]["model"] == "tiny"
    picker = replies[3]["result"]["results"]["picker"]
    assert picker["ok"] is False and picker["error"]["code"] in ("unavailable", "timeout")
    assert replies[4]["error"]["code"] == -32601
    # stdout is protocol only; logs go to stderr.
    assert b"ready (stdio)" in proc.stderr


def test_version_matches_pyproject() -> None:
    pyproject = Path(__file__).resolve().parents[1] / "pyproject.toml"
    assert tomllib.loads(pyproject.read_text(encoding="utf-8"))["project"]["version"] == __version__
