"""Entry point: ``python -m isensei_sidecar``.

With no arguments it serves JSON-RPC on stdio (how the app runs it). The other
commands are for people setting up or smoke-testing on their own machine:

    isensei-sidecar keys set anthropic        # prompts for the key, stores it in the keychain
    isensei-sidecar keys status
    isensei-sidecar ask picker,checker "Where is the Bold button?" --image calc.png
"""

from __future__ import annotations

import argparse
import asyncio
import base64
import getpass
import json
import logging
import os
import sys
import threading
from pathlib import Path

from isensei_sidecar import __version__
from isensei_sidecar.brain import AdapterError, Brain, ModelsConfig, load_config
from isensei_sidecar.brain.connections import KeptClient
from isensei_sidecar.brain.providers import load_ahead
from isensei_sidecar.brain.types import parse_request
from isensei_sidecar.keys import KeyringStore, KeyStoreError
from isensei_sidecar.methods import build_methods
from isensei_sidecar.redact import setup_logging
from isensei_sidecar.rpc import Server
from isensei_sidecar.voice import Speaker, VoiceConfig, load_voice_config

log = logging.getLogger("isensei_sidecar")

_MEDIA = {".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".webp": "image/webp"}

# How long the process may take to wind down once the app has quit.
EXIT_SECONDS = 2.0


def _load(path: Path | None) -> ModelsConfig:
    try:
        return load_config(path)
    except AdapterError as exc:
        # Keep running so the app can show the problem; every ask reports it.
        log.error("models config: %s", exc.message)
        return ModelsConfig(providers={}, roles={}, source=f"invalid: {exc.message}")


def _load_voice() -> VoiceConfig:
    try:
        return load_voice_config()
    except AdapterError as exc:
        # Answers still show; voice stays off until the file is fixed.
        log.error("voice config: %s", exc.message)
        return VoiceConfig(enabled=False, source=f"invalid: {exc.message}")


def _serve(config_path: Path | None) -> int:
    keys = KeyringStore()
    brain = Brain(_load(config_path), keys, client=KeptClient())
    speaker = Speaker(_load_voice(), keys, lambda: brain.config.local_only)
    methods = build_methods(brain, keys, reload=lambda: load_config(config_path), speaker=speaker)
    log.info("isensei-sidecar %s ready (stdio)", __version__)
    load_ahead(brain.config.kinds_in_use())
    server = Server(methods, on_closed=_leave_soon)
    asyncio.run(server.serve(sys.stdin.buffer, sys.stdout.buffer))
    return 0


def _leave_soon() -> None:
    """The app quit. Drawing on a big window, a name lookup or a library being loaded can't
    be cancelled, only left behind."""
    timer = threading.Timer(EXIT_SECONDS, os._exit, (0,))
    timer.daemon = True
    timer.start()


def _keys(args: argparse.Namespace) -> int:
    store = KeyringStore()
    try:
        if args.action == "set":
            value = getpass.getpass(f"Paste the API key for '{args.name}' (input hidden): ")
            store.set(args.name, value)
            print(f"Stored '{args.name}' in the OS keychain.")
        elif args.action == "delete":
            store.delete(args.name)
            print(f"Deleted '{args.name}'.")
        else:
            config = _load(args.config)
            for name in sorted({p.key for p in config.providers.values() if p.key}):
                print(f"{name}: {'stored' if store.get(name) else 'missing'}")
    except KeyStoreError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    return 0


def _ask(args: argparse.Namespace) -> int:
    content: list[dict[str, str]] = []
    for image in args.image or []:
        path = Path(image)
        media = _MEDIA.get(path.suffix.lower())
        if media is None:
            print(f"error: {path.name}: use PNG, JPEG or WebP", file=sys.stderr)
            return 2
        data = base64.b64encode(path.read_bytes()).decode("ascii")
        content.append({"type": "image", "data": data, "media_type": media})
    content.append({"type": "text", "text": args.question})
    brain = Brain(_load(args.config), KeyringStore())
    try:
        request = parse_request({"messages": [{"role": "user", "content": content}]})
        outcomes = asyncio.run(brain.ask_roles(args.roles.split(","), request))
    except AdapterError as exc:
        print(f"error: {exc.message}", file=sys.stderr)
        return 1
    print(json.dumps({o.role: o.to_json() for o in outcomes}, ensure_ascii=False, indent=2))
    return 0 if all(o.result for o in outcomes) else 1


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="isensei-sidecar", description=__doc__.splitlines()[0])
    parser.add_argument("--version", action="store_true", help="print the version and exit")
    parser.add_argument("--config", type=Path, help="models config file (TOML)")
    parser.add_argument("-v", "--verbose", action="store_true", help="debug logging")
    sub = parser.add_subparsers(dest="command")
    keys = sub.add_parser("keys", help="manage API keys in the OS keychain")
    keys.add_argument("action", choices=["set", "delete", "status"])
    keys.add_argument("name", nargs="?", help="key name, e.g. anthropic")
    ask = sub.add_parser("ask", help="ask one or more roles a question (smoke test)")
    ask.add_argument("roles", help="comma-separated roles, e.g. picker,checker")
    ask.add_argument("question")
    ask.add_argument("--image", action="append", help="PNG, JPEG or WebP file; repeatable")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = _parser().parse_args(sys.argv[1:] if argv is None else argv)
    if args.version:
        print(f"isensei-sidecar {__version__}")
        return 0
    setup_logging(logging.DEBUG if args.verbose else logging.INFO)
    if args.command == "keys":
        if args.action in ("set", "delete") and not args.name:
            print("error: name the key, e.g. 'keys set anthropic'", file=sys.stderr)
            return 2
        return _keys(args)
    if args.command == "ask":
        return _ask(args)
    return _serve(args.config)


if __name__ == "__main__":
    raise SystemExit(main())
