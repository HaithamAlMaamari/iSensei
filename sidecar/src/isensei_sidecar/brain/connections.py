"""Connections to the providers that stay open between questions.

Opening one takes longer than it looks: finding the address, the handshake, and on a
network with a poor IPv6 route another quarter of a second before IPv4 is tried. A guide
asks two providers every few seconds, so its connections are kept and used again.
"""

from __future__ import annotations

import asyncio
import logging
import time
from collections.abc import Iterable
from http.cookiejar import CookieJar, DefaultCookiePolicy
from typing import Any

import httpx2

from isensei_sidecar.brain.config import ProviderConfig
from isensei_sidecar.privacy import is_local_url

log = logging.getLogger(__name__)

# An idle connection is used again for this long. Longer, and a router or the provider may
# have dropped it without saying so.
KEEP_SECONDS = 90.0
# A kept connection that was closed meanwhile fails at once. Later failures are the
# provider's: the question may have been answered and charged, so it isn't sent again.
STALE_SECONDS = 1.0
CONNECT_SECONDS = 10.0

_HOME = {
    "anthropic": "https://api.anthropic.com",
    "gemini": "https://generativelanguage.googleapis.com",
    "openai": "https://api.openai.com",
}


class DirectClient(httpx2.AsyncClient):
    """Goes straight to a server on this machine. Everything else takes the system's proxy,
    if there is one: a company's proxy must not see what is asked of a local model."""

    def _transport_for_url(self, url: httpx2.URL) -> httpx2.AsyncBaseTransport:
        return self._transport if is_local_url(str(url)) else super()._transport_for_url(url)


class KeptClient(DirectClient):
    """One client for all questions. The SDKs close the client they were given after each
    question; this one stays open until :meth:`close_for_good`. Use it in one event loop."""

    def __init__(self, transport: httpx2.AsyncBaseTransport | None = None) -> None:
        super().__init__(
            transport=transport,
            follow_redirects=True,
            # A cookie would tie one question to the next. None is taken from any site.
            cookies=CookieJar(DefaultCookiePolicy(allowed_domains=[])),
            limits=httpx2.Limits(keepalive_expiry=KEEP_SECONDS),
        )

    async def aclose(self) -> None:
        pass

    async def close_for_good(self) -> None:
        await super().aclose()

    async def send(self, request: httpx2.Request, **kwargs: Any) -> httpx2.Response:
        started = time.monotonic()
        try:
            return await super().send(request, **kwargs)
        except (httpx2.RemoteProtocolError, httpx2.ReadError, httpx2.WriteError):
            if time.monotonic() - started > STALE_SECONDS:
                raise
        log.info("a kept connection had been closed, opening a new one")
        return await super().send(request, **kwargs)


async def open_ahead(client: httpx2.AsyncClient, providers: Iterable[ProviderConfig]) -> None:
    """Opens a connection to each provider before there is a question for it. Asks for the
    provider's bare address: no key, no question, nothing about the person."""

    async def one(url: str) -> None:
        try:
            await client.get(url, timeout=CONNECT_SECONDS)
        except httpx2.HTTPError as exc:  # the question will report it, if it is still so
            log.info("could not connect ahead: %s", type(exc).__name__)

    bases = (httpx2.URL(p.base_url or _HOME[p.kind]) for p in providers)
    homes = {str(b.copy_with(raw_path=b"/")) for b in bases}
    await asyncio.gather(*(one(h) for h in sorted(homes)))
