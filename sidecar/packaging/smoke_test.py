"""Smoke test for the packaged sidecar: does the frozen build start, answer over
stdio, and load every provider SDK? Standard library only.

    python sidecar/packaging/smoke_test.py path/to/isensei-sidecar.exe [--keychain]

No network call leaves the machine: every provider is pointed at a closed local
port, so a working build answers "unavailable" for each role. With --keychain it
also stores a dummy key for each cloud provider that has none (and removes it
afterwards), to reach the cloud SDK code paths. Use that on CI or a test VM only.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

CONFIG = """
[providers.anthropic]
kind = "anthropic"
base_url = "http://127.0.0.1:9"
key = "anthropic"

[providers.gemini]
kind = "gemini"
base_url = "http://127.0.0.1:9"
key = "gemini"

[providers.openai]
kind = "openai"
base_url = "http://127.0.0.1:9/v1"
key = "openai"

[roles.picker]
provider = "anthropic"
model = "smoke"

[roles.checker]
provider = "gemini"
model = "smoke"

[roles.grounder]
provider = "openai"
model = "smoke"
"""


class Session:
    def __init__(self, exe: str, env: dict[str, str]) -> None:
        self.proc = subprocess.Popen(  # noqa: S603 - the exe under test
            [exe],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            env=env,
        )
        self.next_id = 0

    def call(self, method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        if self.proc.stdin is None or self.proc.stdout is None:
            raise SystemExit("sidecar pipes are not open")
        self.next_id += 1
        msg = {"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params or {}}
        self.proc.stdin.write(json.dumps(msg).encode() + b"\n")
        self.proc.stdin.flush()
        reply: dict[str, Any] = json.loads(self.proc.stdout.readline())
        if "error" in reply:
            raise SystemExit(f"{method} failed: {reply['error']}")
        result: dict[str, Any] = reply["result"]
        return result

    def close(self) -> int:
        if self.proc.stdin is not None:
            self.proc.stdin.close()  # the sidecar exits when stdin closes
        return self.proc.wait(timeout=30)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("exe")
    parser.add_argument("--keychain", action="store_true")
    args = parser.parse_args()

    out = subprocess.run(  # noqa: S603
        [args.exe, "--version"], capture_output=True, text=True, check=True, timeout=60
    )
    print(out.stdout.strip())

    with tempfile.TemporaryDirectory() as tmp:
        config = Path(tmp) / "models.toml"
        config.write_text(CONFIG, encoding="utf-8")
        env = dict(os.environ, ISENSEI_MODELS_CONFIG=str(config), PYTHONUTF8="1")
        s = Session(args.exe, env)
        print("ping:", s.call("system.ping"))
        added: list[str] = []
        try:
            if args.keychain:
                for name, present in s.call("keys.status").items():
                    if not present:
                        s.call("keys.set", {"name": name, "value": f"smoke-test-{name}-0000"})
                        added.append(name)
            text = {"role": "user", "content": "أين زر الحفظ؟ Where is Save?"}
            reply = s.call(
                "models.ask",
                {"roles": ["picker", "checker", "grounder"], "request": {"messages": [text]}},
            )
            codes = {role: r.get("error", {}).get("code") for role, r in reply["results"].items()}
            print("ask:", codes)
            want = "unavailable" if args.keychain else None
            for role, code in codes.items():
                # Without --keychain a missing key is fine; an import error is not.
                if code not in ("unavailable", "no_key") or (want and code != want):
                    raise SystemExit(
                        f"{role}: expected '{want or 'unavailable/no_key'}', got {code}"
                    )
        finally:
            for name in added:
                s.call("keys.delete", {"name": name})
            status = s.close()
    if status != 0:
        raise SystemExit(f"sidecar exited with {status}")
    print("sidecar smoke test passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
