"""Spoken explanations: voice settings, speakable text and the cloud voices.

Cloud voices are faked with httpx2.MockTransport; nothing here calls a real service.
"""

from __future__ import annotations

import asyncio
import base64
import tomllib
from pathlib import Path
from typing import Any

import httpx2
import pytest

from isensei_sidecar.brain import Brain
from isensei_sidecar.brain.config import builtin_config
from isensei_sidecar.brain.types import AdapterError
from isensei_sidecar.keys import MemoryStore
from isensei_sidecar.methods import build_methods
from isensei_sidecar.rpc import RpcError
from isensei_sidecar.voice import Speaker, VoiceConfig
from isensei_sidecar.voice.config import (
    load_voice_config,
    parse_voice_config,
    to_toml,
    with_changes,
)
from isensei_sidecar.voice.text import language_of, speakable, ssml

AZURE_KEY = "azure0000000000000000000000000000speech"
ELEVEN_KEY = "sk_eleven000000000000000000000000000labs"
MP3 = b"ID3\x04fake-mp3"


class FakeVoice:
    """Answers every request with MP3 bytes, or with an error status."""

    def __init__(self, status: int = 200, body: Any = None) -> None:
        self.status = status
        self.body = body
        self.seen: list[httpx2.Request] = []

    def handler(self, request: httpx2.Request) -> httpx2.Response:
        self.seen.append(request)
        if self.status != 200:
            return httpx2.Response(self.status, json=self.body or {"error": "nope"})
        return httpx2.Response(200, content=MP3, headers={"Content-Type": "audio/mpeg"})

    def transport(self) -> httpx2.MockTransport:
        return httpx2.MockTransport(self.handler)


def speaker(
    fake: FakeVoice,
    config: VoiceConfig | None = None,
    keys: dict[str, str] | None = None,
    local_only: bool = False,
) -> Speaker:
    return Speaker(
        config or VoiceConfig(),
        MemoryStore(keys or {}),
        lambda: local_only,
        transport=fake.transport(),
    )


def run(coro: Any) -> Any:
    return asyncio.run(coro)


# --- settings file ---------------------------------------------------------


def test_defaults_without_a_file(tmp_path: Path) -> None:
    config = load_voice_config(tmp_path / "voice.toml")
    assert config.enabled and config.engine == "auto"
    assert config.azure_voices["ar"].startswith("ar-")
    assert config.builtin_voices == {"en": "", "ar": ""}


def test_a_file_from_notepad(tmp_path: Path) -> None:
    path = tmp_path / "voice.toml"
    path.write_text("# صوت\nenabled = false\n", encoding="utf-8-sig")
    assert load_voice_config(path).enabled is False
    path.write_bytes("# صوت\nenabled = false\n".encode("cp1256"))
    with pytest.raises(AdapterError) as info:
        load_voice_config(path)
    assert info.value.code == "config" and "UTF-8" in info.value.message


def test_region_as_azure_shows_it() -> None:
    for written in ("UAE North", "uae-north", " uaenorth "):
        config = parse_voice_config({"azure": {"region": written}}, "test")
        assert config.azure_region == "uaenorth"


def test_file_round_trips() -> None:
    config = parse_voice_config(
        {
            "enabled": False,
            "engine": "azure",
            "azure": {"region": "UAENorth", "voice_ar": "ar-OM-AyshaNeural"},
            "builtin": {"voice_ar": "Microsoft Naayf"},
        },
        "test",
    )
    assert config.azure_region == "uaenorth"
    again = parse_voice_config(tomllib.loads(to_toml(config)), "test")
    assert again.summary() == config.summary()


@pytest.mark.parametrize(
    "data",
    [
        {"engine": "loud"},
        {"enabled": "yes"},
        {"azure": {"key": AZURE_KEY}},  # a key pasted into the file is refused
        {"azure": {"region": "https://evil.example"}},
        {"azure": {"voice_en": "<voice>"}},
        {"elevenlabs": {"voice_ar": "../../v1/user"}},
        {"voices": {}},
    ],
)
def test_bad_files_fail_loudly(data: dict[str, Any]) -> None:
    with pytest.raises(AdapterError) as err:
        parse_voice_config(data, "test")
    assert err.value.code == "config"


def test_changes_keep_other_settings() -> None:
    config = parse_voice_config({"azure": {"region": "uaenorth"}}, "file")
    changed = with_changes(config, {"engine": "builtin", "builtin": {"voice_ar": "Hoda"}})
    assert changed.engine == "builtin"
    assert changed.azure_region == "uaenorth"
    assert changed.builtin_voices == {"en": "", "ar": "Hoda"}
    with pytest.raises(AdapterError):
        with_changes(config, {"azure": {"key": "x"}})


# --- text --------------------------------------------------------------------


def test_speakable_keeps_the_words() -> None:
    shown = "اضغط ⁨**Bold**⁩ في الشريط ٣ مرات."
    assert speakable(shown) == "اضغط Bold في الشريط 3 مرات."
    assert speakable("  Click   `Format`\n then OK. ") == "Click Format then OK."


def test_speakable_cuts_long_text_at_a_sentence() -> None:
    text = "First sentence here. " * 40
    out = speakable(text, limit=100)
    assert len(out) <= 100 and out.endswith(".")


def test_language_from_hint_or_letters() -> None:
    assert language_of("Click Bold", None) == "en"
    assert language_of("اضغط", None) == "ar"
    assert language_of("Click", "ar") == "ar"
    assert language_of("اضغط", "fr") == "ar"


def test_ssml_escapes_text() -> None:
    out = ssml('Use <Ctrl> & "B"', "en-US-AvaNeural")
    assert "&lt;Ctrl&gt; &amp;" in out
    assert 'xml:lang="en-US"' in out and 'name="en-US-AvaNeural"' in out
    assert 'xml:lang="ar-AE"' in ssml("اضغط", "ar-AE-FatimaNeural")


# --- choosing and speaking ---------------------------------------------------


def test_off_says_nothing() -> None:
    fake = FakeVoice()
    out = run(speaker(fake, VoiceConfig(enabled=False)).speak("Click Bold.", "en"))
    assert out == {"engine": "off"}
    assert not fake.seen


def test_no_cloud_key_uses_the_builtin_voice() -> None:
    fake = FakeVoice()
    out = run(speaker(fake).speak("اضغط على زر الخط العريض.", "ar"))
    assert out["engine"] == "builtin" and out["language"] == "ar"
    assert out["text"] == "اضغط على زر الخط العريض."
    assert "fallback" not in out
    assert not fake.seen


def test_azure_request_and_cache() -> None:
    fake = FakeVoice()
    config = VoiceConfig(azure_region="uaenorth")
    s = speaker(fake, config, {"azure-speech": AZURE_KEY})
    out = run(s.speak("اضغط على زر الخط العريض.", "ar"))
    assert out["engine"] == "azure" and out["format"] == "mp3"
    assert base64.b64decode(out["audio"]) == MP3
    request = fake.seen[0]
    assert request.url == "https://uaenorth.tts.speech.microsoft.com/cognitiveservices/v1"
    assert request.headers["Ocp-Apim-Subscription-Key"] == AZURE_KEY
    assert request.headers["Content-Type"] == "application/ssml+xml"
    body = request.content.decode("utf-8")
    assert "ar-AE-HamdanNeural" in body and "اضغط على زر الخط العريض." in body
    # The same answer again is served from memory.
    again = run(s.speak("اضغط على زر الخط العريض.", "ar"))
    assert again["audio"] == out["audio"] and len(fake.seen) == 1


def test_azure_needs_a_region_before_auto_picks_it() -> None:
    fake = FakeVoice()
    out = run(speaker(fake, keys={"azure-speech": AZURE_KEY}).speak("Click Bold.", "en"))
    assert out["engine"] == "builtin"


def test_elevenlabs_request() -> None:
    fake = FakeVoice()
    s = speaker(fake, VoiceConfig(engine="elevenlabs"), {"elevenlabs": ELEVEN_KEY})
    out = run(s.speak("Click Bold.", "en"))
    assert out["engine"] == "elevenlabs"
    request = fake.seen[0]
    assert request.url.host == "api.elevenlabs.io"
    assert request.url.path.endswith("/JBFqnCBsd6RMkjVDRZzb")
    assert request.headers["xi-api-key"] == ELEVEN_KEY
    assert b'"model_id":"eleven_multilingual_v2"' in request.content.replace(b" ", b"")


def test_cloud_failure_falls_back_and_hides_the_key() -> None:
    fake = FakeVoice(401, {"error": f"bad key {AZURE_KEY}"})
    config = VoiceConfig(engine="azure", azure_region="uaenorth")
    out = run(speaker(fake, config, {"azure-speech": AZURE_KEY}).speak("Click Bold.", "en"))
    assert out["engine"] == "builtin"
    assert out["fallback"]["code"] == "auth"
    assert AZURE_KEY not in str(out)


def test_out_of_credit_is_reported() -> None:
    fake = FakeVoice(402, {"detail": "quota exceeded"})
    config = VoiceConfig(engine="elevenlabs")
    out = run(speaker(fake, config, {"elevenlabs": ELEVEN_KEY}).speak("Click.", "en"))
    assert out["fallback"]["code"] == "no_credit"


def test_chosen_cloud_voice_without_key_falls_back() -> None:
    fake = FakeVoice()
    out = run(speaker(fake, VoiceConfig(engine="azure", azure_region="uaenorth")).speak("Hi", "en"))
    assert out["engine"] == "builtin" and out["fallback"]["code"] == "no_key"


def test_local_only_never_calls_the_cloud() -> None:
    fake = FakeVoice()
    config = VoiceConfig(engine="azure", azure_region="uaenorth")
    s = speaker(fake, config, {"azure-speech": AZURE_KEY}, local_only=True)
    out = run(s.speak("Click Bold.", "en"))
    assert out["engine"] == "builtin" and out["fallback"]["code"] == "local_only"
    assert not fake.seen
    with pytest.raises(AdapterError):
        run(s.test("azure", "Hello", "en"))


def test_trying_a_key_does_not_save_it() -> None:
    fake = FakeVoice()
    keys = MemoryStore({})
    s = Speaker(VoiceConfig(), keys, transport=fake.transport())
    out = run(s.test("azure", "Hello", "en", {"azure": {"region": "westeurope"}}, AZURE_KEY))
    assert out["engine"] == "azure"
    assert fake.seen[0].url.host == "westeurope.tts.speech.microsoft.com"
    assert keys.get("azure-speech") is None
    assert s.config.azure_region == ""  # unsaved changes are not kept


def test_test_raises_instead_of_falling_back() -> None:
    fake = FakeVoice(401)
    s = speaker(fake, VoiceConfig(azure_region="uaenorth"), {"azure-speech": AZURE_KEY})
    with pytest.raises(AdapterError) as err:
        run(s.test("azure", "Hello", "en"))
    assert err.value.code == "auth"
    s = speaker(FakeVoice(403), VoiceConfig(azure_region="uaenorth"), {"azure-speech": AZURE_KEY})
    with pytest.raises(AdapterError) as err:
        run(s.test("azure", "Hello", "en"))
    assert err.value.code == "auth"


# --- JSON-RPC methods --------------------------------------------------------


def methods(tmp_path: Path, keys: MemoryStore) -> dict[str, Any]:
    brain = Brain(builtin_config(), keys)
    s = Speaker(VoiceConfig(), keys, lambda: brain.config.local_only)
    return build_methods(brain, keys, speaker=s, voice_save_path=lambda: tmp_path / "voice.toml")


def test_methods_save_and_report(tmp_path: Path) -> None:
    keys = MemoryStore({"elevenlabs": ELEVEN_KEY})
    m = methods(tmp_path, keys)
    config = run(m["voice.config"]({}))
    assert config["stored"] == {"azure": False, "elevenlabs": True}
    assert ELEVEN_KEY not in str(config)
    saved = run(m["voice.save"]({"changes": {"engine": "builtin"}}))
    assert saved["engine"] == "builtin"
    assert load_voice_config(tmp_path / "voice.toml").engine == "builtin"
    out = run(m["voice.speak"]({"text": "Click Bold.", "language": "en"}))
    assert out["engine"] == "builtin"


def test_methods_reject_bad_params(tmp_path: Path) -> None:
    m = methods(tmp_path, MemoryStore({}))
    with pytest.raises(RpcError):
        run(m["voice.speak"]({"text": 3}))
    with pytest.raises(RpcError):
        run(m["voice.save"]({"changes": {"engine": "loud"}}))
    with pytest.raises(RpcError):
        run(m["voice.test"]({"engine": "nope", "text": "hi"}))


def test_plan_says_which_voice_without_calling_anyone() -> None:
    fake = FakeVoice()
    assert speaker(fake).plan("ar") == {"engine": "builtin", "language": "ar", "voice": ""}
    assert speaker(fake, VoiceConfig(enabled=False)).plan("ar") == {"engine": "off"}
    azure = speaker(fake, VoiceConfig(azure_region="uaenorth"), {"azure-speech": AZURE_KEY})
    assert azure.plan("ar")["engine"] == "azure"
    local = speaker(
        fake, VoiceConfig(azure_region="uaenorth"), {"azure-speech": AZURE_KEY}, local_only=True
    )
    assert local.plan("en")["engine"] == "builtin"
    assert not fake.seen


def test_elevenlabs_has_no_english_voice_as_the_arabic_default() -> None:
    fake = FakeVoice()
    s = speaker(fake, VoiceConfig(engine="elevenlabs"), {"elevenlabs": ELEVEN_KEY})
    assert s.plan("ar")["engine"] == "builtin"
    out = run(s.speak("اضغط على زر الخط العريض.", "ar"))
    assert out["engine"] == "builtin" and out["fallback"]["code"] == "config"
    assert not fake.seen


def test_a_slow_cloud_voice_gives_way_quickly() -> None:
    def slow(_request: httpx2.Request) -> httpx2.Response:
        raise httpx2.ReadTimeout("slow")

    s = Speaker(
        VoiceConfig(azure_region="uaenorth"),
        MemoryStore({"azure-speech": AZURE_KEY}),
        transport=httpx2.MockTransport(slow),
    )
    out = run(s.speak("Click Bold.", "en"))
    assert out["engine"] == "builtin" and out["fallback"]["code"] == "timeout"
    from isensei_sidecar.voice.speaker import SPEAK_TIMEOUT_S

    assert SPEAK_TIMEOUT_S <= 5
