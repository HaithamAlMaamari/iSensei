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

from isensei_sidecar.brain.config import ModelsConfig, ProviderConfig
from isensei_sidecar.brain.connections import DirectClient, KeptClient, open_ahead
from isensei_sidecar.brain.providers import make_provider
from isensei_sidecar.brain.types import AdapterError, ChatRequest, ChatResult
from isensei_sidecar.keys import KeyStore, KeyStoreError
from isensei_sidecar.privacy import scrub_request
from isensei_sidecar.redact import redact

log = logging.getLogger(__name__)

MAX_ROLES_PER_CALL = 4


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
    """The model adapter. ``transport`` is for tests (recorded responses). ``client`` keeps
    connections open between questions; without it each question opens its own."""

    def __init__(
        self,
        config: ModelsConfig,
        keys: KeyStore,
        transport: httpx2.AsyncBaseTransport | None = None,
        clock: Callable[[], float] = time.monotonic,
        client: KeptClient | None = None,
    ) -> None:
        self.config = config
        self._keys = keys
        self._transport = transport
        self._clock = clock
        self._client = client

    def with_keys(self, keys: KeyStore) -> Brain:
        """The same brain reading another key store, e.g. to try a key before saving it."""
        return Brain(self.config, keys, self._transport, self._clock, self._client)

    async def connect(self, roles: Sequence[str]) -> None:
        """Opens the connections these roles will need, so that the next question doesn't
        wait for them. Only to providers a question could call: allowed, not on this
        machine, and with a key stored."""
        if self._client is None or self.config.local_only:
            return
        wanted: dict[str, ProviderConfig] = {}
        for name in roles:
            if name not in self.config.roles:
                continue
            _, provider = self.config.role(name)
            if not provider.is_local and self._has_key(provider):
                wanted[provider.id] = provider
        await open_ahead(self._client, wanted.values())

    def _has_key(self, provider: ProviderConfig) -> bool:
        try:
            return provider.key is not None and bool(self._keys.get(provider.key))
        except KeyStoreError:
            return False

    def _http_client(self, provider: ProviderConfig) -> httpx2.AsyncClient | None:
        if self._client is not None:
            return self._client
        if self._transport is None:
            # Each SDK's own default client, which would take a local question to the proxy.
            return DirectClient(follow_redirects=True) if provider.is_local else None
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
        provider = make_provider(provider_cfg, api_key, self._http_client(provider_cfg))
        started = self._clock()
        result = await provider.complete(role, request)
        latency = int((self._clock() - started) * 1000)
        log.info(
            "role=%s provider=%s model=%s ms=%d", role_name, provider_cfg.id, role.model, latency
        )
        return replace(result, latency_ms=latency)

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
