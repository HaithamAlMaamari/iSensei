"""Pick the voice for an answer and fetch its audio.

Order: voice off → nothing; local-only mode → built-in voice; the chosen cloud
voice (``auto`` means Azure if its key and region are set, else ElevenLabs if
its key is set) → MP3 audio; no cloud key, or the cloud voice failed → the
built-in voice, with the reason, so the answer is still spoken.
"""

from __future__ import annotations

import base64
import logging
from collections import OrderedDict
from collections.abc import Callable
from typing import Any

import httpx2

from isensei_sidecar.brain.types import AdapterError
from isensei_sidecar.keys import KeyStore, KeyStoreError, TrialStore
from isensei_sidecar.redact import redact
from isensei_sidecar.voice.config import AZURE_KEY, ELEVENLABS_KEY, VoiceConfig, with_changes
from isensei_sidecar.voice.engines import Azure, CloudVoice, ElevenLabs
from isensei_sidecar.voice.text import language_of, speakable

log = logging.getLogger(__name__)

CACHE_SIZE = 32
# An answer is spoken right after the pointer lands; a slow cloud voice gives way
# to the computer's voice quickly. The settings test may wait longer.
SPEAK_TIMEOUT_S = 5.0
TEST_TIMEOUT_S = 15.0
KEY_NAMES = {"azure": AZURE_KEY, "elevenlabs": ELEVENLABS_KEY}


class Speaker:
    """``transport`` is for tests (a fake voice service)."""

    def __init__(
        self,
        config: VoiceConfig,
        keys: KeyStore,
        local_only: Callable[[], bool] = lambda: False,
        transport: httpx2.AsyncBaseTransport | None = None,
    ) -> None:
        self.config = config
        self._keys = keys
        self._local_only = local_only
        self._transport = transport
        # Audio of recent answers, in memory only (never on disk).
        self._cache: OrderedDict[tuple[str, ...], bytes] = OrderedDict()

    def _key(self, keys: KeyStore, engine: str) -> str | None:
        try:
            return keys.get(KEY_NAMES[engine])
        except KeyStoreError as exc:
            log.info("voice: keychain unavailable: %s", exc)
            return None

    def stored_keys(self) -> dict[str, bool]:
        return {engine: self._key(self._keys, engine) is not None for engine in KEY_NAMES}

    def _cloud(
        self, config: VoiceConfig, keys: KeyStore, engine: str, timeout_s: float
    ) -> CloudVoice:
        key = self._key(keys, engine) or ""
        if engine == "azure":
            return Azure(key, config.azure_region, self._transport, timeout_s)
        return ElevenLabs(key, config.elevenlabs_model, self._transport, timeout_s)

    def _choose(self, config: VoiceConfig) -> str:
        """The engine to try first: builtin, azure or elevenlabs."""
        if config.engine != "auto":
            return config.engine
        if config.azure_region and self._key(self._keys, "azure"):
            return "azure"
        if self._key(self._keys, "elevenlabs"):
            return "elevenlabs"
        return "builtin"

    @staticmethod
    def _voice(config: VoiceConfig, engine: str, lang: str) -> str:
        if engine == "azure":
            return config.azure_voices[lang]
        if engine == "elevenlabs":
            return config.elevenlabs_voices[lang]
        return config.builtin_voices[lang]

    async def _audio(
        self, config: VoiceConfig, keys: KeyStore, engine: str, voice: str, text: str
    ) -> tuple[bytes, bool]:
        detail = config.azure_region if engine == "azure" else config.elevenlabs_model
        cache_key = (engine, detail, voice, text)
        if cache_key in self._cache:
            self._cache.move_to_end(cache_key)
            return self._cache[cache_key], True
        if not voice:
            raise AdapterError("config", f"no {engine} voice is set for this language")
        audio = await self._cloud(config, keys, engine, SPEAK_TIMEOUT_S).synthesize(text, voice)
        self._cache[cache_key] = audio
        while len(self._cache) > CACHE_SIZE:
            self._cache.popitem(last=False)
        return audio, False

    @staticmethod
    def _builtin(
        config: VoiceConfig, text: str, lang: str, fallback: AdapterError | None = None
    ) -> dict[str, Any]:
        out: dict[str, Any] = {
            "engine": "builtin",
            "language": lang,
            "voice": config.builtin_voices[lang],
            "text": text,
        }
        if fallback is not None:
            out["fallback"] = {"code": fallback.code, "message": redact(fallback.message)}
        return out

    def plan(self, language: str | None) -> dict[str, Any]:
        """Which voice would read an answer in ``language``, without calling any
        service: ``off``, ``builtin`` (with the chosen system voice name), or a
        cloud engine. Lets the app warn before an answer would go unheard."""
        config = self.config
        if not config.enabled:
            return {"engine": "off"}
        lang = "ar" if language == "ar" else "en"
        engine = self._choose(config)
        if engine != "builtin" and (self._local_only() or not self._voice(config, engine, lang)):
            engine = "builtin"
        return {"engine": engine, "language": lang, "voice": self._voice(config, engine, lang)}

    async def speak(self, text: str, language: str | None) -> dict[str, Any]:
        """What to play for this answer. Never raises for a cloud failure: it falls
        back to the built-in voice and says why."""
        config = self.config
        if not config.enabled:
            return {"engine": "off"}
        clean = speakable(text)
        lang = language_of(clean, language)
        if not clean:
            return {"engine": "off"}
        engine = self._choose(config)
        if engine != "builtin" and self._local_only():
            # Local-only mode: nothing leaves this machine, the answer text included.
            return self._builtin(
                config, clean, lang, AdapterError("local_only", "local-only mode is on")
            )
        if engine == "builtin":
            return self._builtin(config, clean, lang)
        voice = self._voice(config, engine, lang)
        try:
            audio, cached = await self._audio(config, self._keys, engine, voice, clean)
        except AdapterError as exc:
            log.info("voice: %s failed (%s), using the built-in voice", engine, exc.code)
            return self._builtin(config, clean, lang, exc)
        log.info("voice: engine=%s chars=%d cached=%s", engine, len(clean), cached)
        return {
            "engine": engine,
            "language": lang,
            "voice": voice,
            "format": "mp3",
            "audio": base64.b64encode(audio).decode("ascii"),
        }

    async def test(
        self,
        engine: str,
        text: str,
        language: str | None,
        changes: dict[str, Any] | None = None,
        key_value: str | None = None,
    ) -> dict[str, Any]:
        """Try one engine with unsaved settings and, optionally, a pasted key that
        is not saved. Unlike :meth:`speak` it raises instead of falling back."""
        if engine not in ("builtin", "azure", "elevenlabs"):
            raise AdapterError("bad_request", "engine must be builtin, azure or elevenlabs")
        config = with_changes(self.config, changes) if changes else self.config
        clean = speakable(text)
        lang = language_of(clean, language)
        if not clean:
            raise AdapterError("bad_request", "nothing to say")
        if engine == "builtin":
            return self._builtin(config, clean, lang)
        if self._local_only():
            raise AdapterError("local_only", "local-only mode is on, so cloud voices are off")
        keys: KeyStore = self._keys
        if key_value:
            try:
                keys = TrialStore(self._keys, KEY_NAMES[engine], key_value)
            except KeyStoreError as exc:
                raise AdapterError("bad_request", str(exc)) from None
        voice = self._voice(config, engine, lang)
        if not voice:
            raise AdapterError("config", f"no {engine} voice is set for this language")
        audio = await self._cloud(config, keys, engine, TEST_TIMEOUT_S).synthesize(clean, voice)
        return {
            "engine": engine,
            "language": lang,
            "voice": voice,
            "format": "mp3",
            "audio": base64.b64encode(audio).decode("ascii"),
        }
