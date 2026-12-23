"""Ask one or several roles the same question, concurrently.

Each role is played by whatever model the config names, from any provider, so
swapping which model picks, checks or grounds is a config change only.
"""

from __future__ import annotations

import asyncio
import logging
import time
from collections.abc import Callable, Sequence
from dataclasses import dataclass, replace
from typing import Any

import httpx2

from isensei_sidecar.brain.config import (
    ModelsConfig,
    ProviderConfig,
    RoleConfig,
    can_think_less,
)
from isensei_sidecar.brain.providers import make_provider
from isensei_sidecar.brain.types import AdapterError, ChatRequest, ChatResult
from isensei_sidecar.keys import KeyStore, KeyStoreError
from isensei_sidecar.privacy import scrub_request
from isensei_sidecar.redact import redact

log = logging.getLogger(__name__)

MAX_ROLES_PER_CALL = 4

# When a reply is far slower than usual, so asking the same model again is worth it.
# On 893 replies of the test runs about 1 in 20 took longer than this: the picker and a
# checker that thinks less rarely pass 8 seconds, a checker with its usual thinking 12.
SLOW_REPLY_S = 8.0
SLOW_THINKING_REPLY_S = 12.0

# Failures a second request can get past. The others are answers, or the same every time.
_WORTH_WAITING = frozenset({"timeout", "unavailable", "rate_limit"})


def slow_after(role: RoleConfig, request: ChatRequest) -> float:
    if can_think_less(role) and role.name not in request.light:
        return SLOW_THINKING_REPLY_S
    return SLOW_REPLY_S


@dataclass(frozen=True)
class RoleOutcome:
    role: str
    result: ChatResult | None = None
    error: AdapterError | None = None

    def to_json(self) -> dict[str, Any]:
        if self.result is not None:
            return {"ok": True, "result": self.result.to_json()}
        error = self.error or AdapterError("bad_response", "no result")
        return {"ok": False, "error": error.to_json()}


class Brain:
    """The model adapter. ``transport`` is for tests (recorded responses).

    ``ask_again``: when a cloud model is far slower than usual, send it the same request
    once more and take the first reply. The app does this. The test bench does not,
    because the slower reply is paid for too and would be missing from its cost."""

    def __init__(
        self,
        config: ModelsConfig,
        keys: KeyStore,
        transport: httpx2.AsyncBaseTransport | None = None,
        clock: Callable[[], float] = time.monotonic,
        ask_again: bool = False,
    ) -> None:
        self.config = config
        self._keys = keys
        self._transport = transport
        self._clock = clock
        self._ask_again = ask_again

    def with_keys(self, keys: KeyStore) -> Brain:
        """The same brain reading another key store, e.g. to try a key before saving it."""
        return Brain(self.config, keys, self._transport, self._clock, self._ask_again)

    def _http_client(self) -> httpx2.AsyncClient | None:
        if self._transport is None:
            return None  # each SDK's own default client
        return httpx2.AsyncClient(transport=self._transport)

    async def ask(self, role_name: str, request: ChatRequest) -> ChatResult:
        role, provider_cfg = self.config.role(role_name)
        # WP7 privacy gate: the one place every model call passes through.
        if self.config.local_only and not provider_cfg.is_local:
            raise AdapterError(
                "local_only",
                f"local-only mode is on, so '{provider_cfg.id}' (a cloud model) is not called",
            )
        request, hidden = scrub_request(request)
        if hidden:
            log.info("privacy: hid secrets in %d text part(s)", hidden)
        api_key: str | None = None
        if provider_cfg.key is not None:
            try:
                api_key = self._keys.get(provider_cfg.key)
            except KeyStoreError as exc:
                raise AdapterError("no_key", str(exc)) from None
            if not api_key:
                raise AdapterError(
                    "no_key", f"no API key stored as '{provider_cfg.key}' for '{provider_cfg.id}'"
                )
        started = self._clock()
        result = await self._first_reply(role, provider_cfg, api_key, request)
        latency = int((self._clock() - started) * 1000)
        log.info(
            "role=%s provider=%s model=%s ms=%d", role_name, provider_cfg.id, role.model, latency
        )
        return replace(result, latency_ms=latency)

    async def _first_reply(
        self, role: RoleConfig, config: ProviderConfig, api_key: str | None, request: ChatRequest
    ) -> ChatResult:
        def send() -> asyncio.Task[ChatResult]:
            provider = make_provider(config, api_key, self._http_client())
            return asyncio.create_task(provider.complete(role, request))

        waiting = {send()}
        try:
            # A model on this machine would only get slower with a second request.
            if self._ask_again and not config.is_local:
                done, _ = await asyncio.wait(waiting, timeout=slow_after(role, request))
                if not done:
                    log.info("role=%s is slow, asking once more", role.name)
                    waiting.add(send())
            while True:
                done, waiting = await asyncio.wait(waiting, return_when=asyncio.FIRST_COMPLETED)
                failed = [task.exception() for task in done]
                for task in done:
                    if task.exception() is None:
                        return task.result()
                error = next(e for e in failed if e is not None)
                worth_waiting = isinstance(error, AdapterError) and error.code in _WORTH_WAITING
                if not waiting or not worth_waiting:
                    raise error
        finally:
            for task in waiting:
                task.cancel()

    async def _ask_safely(self, role_name: str, request: ChatRequest) -> RoleOutcome:
        try:
            return RoleOutcome(role_name, result=await self.ask(role_name, request))
        except AdapterError as exc:
            log.info("role=%s failed: %s", role_name, exc.code)
            return RoleOutcome(role_name, error=AdapterError(exc.code, redact(exc.message)))
        except Exception as exc:  # an SDK bug must not take the other roles down
            log.exception("role=%s crashed", role_name)
            message = redact(f"{type(exc).__name__}: {exc}")[:400]
            return RoleOutcome(role_name, error=AdapterError("bad_response", message))

    async def ask_roles(self, roles: Sequence[str], request: ChatRequest) -> list[RoleOutcome]:
        """Ask every role at once. One failing role never hides the others' answers."""
        if not roles:
            raise AdapterError("bad_request", "name at least one role")
        if len(roles) > MAX_ROLES_PER_CALL or len(set(roles)) != len(roles):
            raise AdapterError("bad_request", f"name up to {MAX_ROLES_PER_CALL} distinct roles")
        return list(await asyncio.gather(*(self._ask_safely(r, request) for r in roles)))
