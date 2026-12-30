"""Cloud voices: Azure AI Speech (default) and ElevenLabs (optional).

Each takes text and a voice and returns MP3 bytes. Plain HTTPS calls with the
user's key from the keychain; errors map to the same codes as the model adapter.
"""

from __future__ import annotations

from typing import Protocol
from urllib.parse import quote

import httpx2

from isensei_sidecar.brain.providers import error_from_status
from isensei_sidecar.brain.types import AdapterError
from isensei_sidecar.voice.text import ssml

TIMEOUT_S = 15.0
USER_AGENT = "iSensei"
AZURE_FORMAT = "audio-24khz-48kbitrate-mono-mp3"
ELEVENLABS_FORMAT = "mp3_44100_64"


class CloudVoice(Protocol):
    name: str

    async def synthesize(self, text: str, voice: str) -> bytes: ...


async def _post(
    transport: httpx2.AsyncBaseTransport | None,
    timeout_s: float,
    url: str,
    headers: dict[str, str],
    *,
    content: bytes | None = None,
    json: dict[str, object] | None = None,
    params: dict[str, str] | None = None,
) -> bytes:
    try:
        async with httpx2.AsyncClient(transport=transport, timeout=timeout_s) as client:
            response = await client.post(
                url, headers=headers, content=content, json=json, params=params
            )
    except httpx2.TimeoutException:
        raise AdapterError("timeout", "the voice service timed out") from None
    except httpx2.HTTPError as exc:
        message = f"could not reach the voice service: {type(exc).__name__}"
        raise AdapterError("unavailable", message) from None
    if response.status_code != 200:
        try:
            body: object = response.json()
        except ValueError:
            body = response.text[:400] or None  # Azure says no more than the status
        detail = body if isinstance(body, str) else str(body or "")
        raise error_from_status(response.status_code, detail, body)
    audio = response.content
    if not audio:
        raise AdapterError("bad_response", "the voice service sent no audio")
    return audio


class Azure:
    """Azure AI Speech text to speech (REST). The key is tied to a region."""

    name = "azure"

    def __init__(
        self,
        key: str,
        region: str,
        transport: httpx2.AsyncBaseTransport | None = None,
        timeout_s: float = TIMEOUT_S,
    ) -> None:
        if not key:
            raise AdapterError("no_key", "no Azure Speech key is stored")
        if not region:
            raise AdapterError("config", "set the Azure region that the Speech key belongs to")
        self._key = key
        self._url = f"https://{region}.tts.speech.microsoft.com/cognitiveservices/v1"
        self._transport = transport
        self._timeout_s = timeout_s

    async def synthesize(self, text: str, voice: str) -> bytes:
        headers = {
            "Ocp-Apim-Subscription-Key": self._key,
            "Content-Type": "application/ssml+xml",
            "X-Microsoft-OutputFormat": AZURE_FORMAT,
            "User-Agent": USER_AGENT,
        }
        return await _post(
            self._transport,
            self._timeout_s,
            self._url,
            headers,
            content=ssml(text, voice).encode("utf-8"),
        )


class ElevenLabs:
    """ElevenLabs text to speech. Its multilingual model reads Arabic and English."""

    name = "elevenlabs"
    BASE_URL = "https://api.elevenlabs.io/v1/text-to-speech/"

    def __init__(
        self,
        key: str,
        model: str,
        transport: httpx2.AsyncBaseTransport | None = None,
        timeout_s: float = TIMEOUT_S,
    ) -> None:
        if not key:
            raise AdapterError("no_key", "no ElevenLabs key is stored")
        self._key = key
        self._model = model
        self._transport = transport
        self._timeout_s = timeout_s

    async def synthesize(self, text: str, voice: str) -> bytes:
        headers = {"xi-api-key": self._key, "Accept": "audio/mpeg", "User-Agent": USER_AGENT}
        return await _post(
            self._transport,
            self._timeout_s,
            self.BASE_URL + quote(voice, safe=""),
            headers,
            json={"text": text, "model_id": self._model},
            params={"output_format": ELEVENLABS_FORMAT},
        )
