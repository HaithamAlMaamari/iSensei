"""JSON-RPC 2.0 over stdio, one JSON object per line (UTF-8).

stdin carries requests from the Tauri core, stdout carries responses, stderr carries
logs. No network port is opened. Request params are never logged, because
``keys.set`` carries an API key.
"""

from __future__ import annotations

import asyncio
import json
import logging
import re
from collections.abc import Awaitable, Callable
from typing import Any, BinaryIO

from isensei_sidecar.redact import redact, redact_values

log = logging.getLogger(__name__)

PARSE_ERROR = -32700
INVALID_REQUEST = -32600
METHOD_NOT_FOUND = -32601
INVALID_PARAMS = -32602
INTERNAL_ERROR = -32603
# Application errors: -32000 to -32099.
APP_ERROR = -32000

# A window's picture comes as raw pixels in base64: 79 MB on a 5K screen, 109 MB on a 6K
# one and 177 MB on an 8K one. That and the window's controls fit; anything bigger is a bug.
MAX_LINE_BYTES = 192 * 1024 * 1024
# The app writes the id before the params, so it can be read from the start of a line.
_ID = re.compile(rb'"id"\s*:\s*(\d{1,20})\s*,')

Handler = Callable[[dict[str, Any]], Awaitable[Any]]


class RpcError(Exception):
    def __init__(self, code: int, message: str, data: Any = None) -> None:
        super().__init__(message)
        self.code = code
        self.message = message
        self.data = data


class Server:
    """``on_closed`` is called as soon as stdin closes, from another thread."""

    def __init__(
        self, methods: dict[str, Handler], on_closed: Callable[[], None] = lambda: None
    ) -> None:
        self._methods = methods
        self._on_closed = on_closed
        self._write_lock = asyncio.Lock()
        self._tasks: set[asyncio.Task[None]] = set()

    async def _send(self, out: BinaryIO, message: dict[str, Any]) -> None:
        # Belt and braces: a result must never carry a key out, even by mistake.
        line = json.dumps(redact_values(message), ensure_ascii=False, separators=(",", ":"))
        async with self._write_lock:
            out.write(line.encode("utf-8") + b"\n")
            out.flush()

    async def handle_line(self, line: bytes) -> dict[str, Any] | None:
        """Handle one request line; return the response, or None for a notification."""
        try:
            message = json.loads(line)
        except (UnicodeDecodeError, json.JSONDecodeError):
            return _error(None, PARSE_ERROR, "parse error")
        if not isinstance(message, dict):
            return _error(None, INVALID_REQUEST, "request must be an object")
        req_id = message.get("id")
        is_notification = "id" not in message
        if (
            message.get("jsonrpc") != "2.0"
            or not isinstance(message.get("method"), str)
            or not (req_id is None or isinstance(req_id, str | int))
            or isinstance(req_id, bool)
        ):
            return None if is_notification else _error(req_id, INVALID_REQUEST, "invalid request")
        method = message["method"]
        params = message.get("params")
        if params is None:
            params = {}
        if not isinstance(params, dict):
            return None if is_notification else _error(req_id, INVALID_PARAMS, "params: object")
        handler = self._methods.get(method)
        if handler is None:
            log.info("unknown method %s", method[:64])
            return None if is_notification else _error(req_id, METHOD_NOT_FOUND, "no such method")
        log.debug("call %s id=%s", method, req_id)
        try:
            result = await handler(params)
        except RpcError as exc:
            response = _error(req_id, exc.code, redact(exc.message), exc.data)
        except Exception:
            log.exception("method %s failed", method)
            response = _error(req_id, INTERNAL_ERROR, "internal error (see sidecar log)")
        else:
            response = {"jsonrpc": "2.0", "id": req_id, "result": result}
        return None if is_notification else response

    async def _run_one(self, line: bytes, out: BinaryIO) -> None:
        response = await self.handle_line(line)
        if response is not None:
            await self._send(out, response)

    def _read(self, inp: BinaryIO) -> bytes:
        line = inp.readline(MAX_LINE_BYTES + 1)
        if not line:
            self._on_closed()
        return line

    async def serve(self, inp: BinaryIO, out: BinaryIO) -> None:
        """Read requests until stdin closes: the app quit, so nobody waits for the
        answers still on their way. Requests run concurrently."""
        while True:
            # A blocking read in a worker thread works with pipes on every OS.
            line = await asyncio.to_thread(self._read, inp)
            if not line:
                break
            if len(line) > MAX_LINE_BYTES:
                await self._send(out, _error(_early_id(line), INVALID_REQUEST, "request too large"))
                # Drop the rest of this oversized line.
                while line and not line.endswith(b"\n"):
                    line = await asyncio.to_thread(inp.readline, MAX_LINE_BYTES)
                continue
            if not line.strip():
                continue
            task = asyncio.create_task(self._run_one(line, out))
            self._tasks.add(task)
            task.add_done_callback(self._tasks.discard)
        for task in self._tasks:
            task.cancel()
        await asyncio.gather(*self._tasks, return_exceptions=True)


def _early_id(line: bytes) -> int | None:
    found = _ID.search(line[:200].split(b'"params"')[0])
    return int(found[1]) if found else None


def _error(req_id: Any, code: int, message: str, data: Any = None) -> dict[str, Any]:
    error: dict[str, Any] = {"code": code, "message": message}
    if data is not None:
        error["data"] = data
    return {"jsonrpc": "2.0", "id": req_id, "error": error}
