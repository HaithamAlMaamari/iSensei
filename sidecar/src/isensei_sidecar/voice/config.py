"""Voice settings: on or off, which engine, which voice per language.

A plain TOML file beside the models config (``voice.toml``). Like the models
file it never holds keys: the Azure and ElevenLabs keys live in the OS keychain
under the fixed names below. Unknown fields are rejected.
"""

from __future__ import annotations

import json
import os
import re
import tomllib
from dataclasses import dataclass, field, replace
from pathlib import Path
from typing import Any, Literal

from isensei_sidecar.brain.config import default_config_path
from isensei_sidecar.brain.types import AdapterError

Engine = Literal["auto", "builtin", "azure", "elevenlabs"]
ENGINES: tuple[Engine, ...] = ("auto", "builtin", "azure", "elevenlabs")
LANGUAGES = ("en", "ar")

CONFIG_ENV = "ISENSEI_VOICE_CONFIG"

# Keychain entry names for the cloud voices (same store as the model keys).
AZURE_KEY = "azure-speech"
ELEVENLABS_KEY = "elevenlabs"

# Azure regions are short lowercase names such as "uaenorth" or "westeurope".
_REGION = re.compile(r"^[a-z][a-z0-9]{1,30}$")
# Voice names and ids: letters, digits and a few separators, nothing that needs escaping.
_VOICE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9 _.:()\-]{0,99}$")

# Chosen by ear on 21 Dec 2026 as the least robotic of the Azure voices tried.
DEFAULT_AZURE_VOICES = {"en": "en-US-AndrewMultilingualNeural", "ar": "ar-AE-HamdanNeural"}
# ElevenLabs premade voice "George" for English. Its premade voices are English
# voices, so Arabic has no default: the user picks an Arabic voice ID, and until
# then Arabic answers use the computer's voice.
DEFAULT_ELEVENLABS_VOICES = {"en": "JBFqnCBsd6RMkjVDRZzb", "ar": ""}
DEFAULT_ELEVENLABS_MODEL = "eleven_multilingual_v2"


@dataclass(frozen=True)
class VoiceConfig:
    enabled: bool = True
    engine: Engine = "auto"
    azure_region: str = ""
    azure_voices: dict[str, str] = field(default_factory=lambda: dict(DEFAULT_AZURE_VOICES))
    elevenlabs_model: str = DEFAULT_ELEVENLABS_MODEL
    elevenlabs_voices: dict[str, str] = field(
        default_factory=lambda: dict(DEFAULT_ELEVENLABS_VOICES)
    )
    # Built-in voices by display name; empty means the system's voice for the language.
    builtin_voices: dict[str, str] = field(default_factory=lambda: {"en": "", "ar": ""})
    source: str = "built-in defaults"

    def summary(self) -> dict[str, Any]:
        return {
            "source": self.source,
            "enabled": self.enabled,
            "engine": self.engine,
            "azure": {"region": self.azure_region, "voices": dict(self.azure_voices)},
            "elevenlabs": {
                "model": self.elevenlabs_model,
                "voices": dict(self.elevenlabs_voices),
            },
            "builtin": {"voices": dict(self.builtin_voices)},
            "keys": {"azure": AZURE_KEY, "elevenlabs": ELEVENLABS_KEY},
        }


def _fail(source: str, message: str) -> AdapterError:
    return AdapterError("config", f"{source}: {message}")


def _check_fields(source: str, where: str, table: Any, allowed: set[str]) -> dict[str, Any]:
    if not isinstance(table, dict):
        raise _fail(source, f"{where} must be a table")
    unknown = sorted(set(table) - allowed)
    if unknown:
        raise _fail(source, f"{where} has unknown field(s) {unknown}; allowed: {sorted(allowed)}")
    return table


def _voices(
    source: str, where: str, table: dict[str, Any], defaults: dict[str, str], allow_empty: bool
) -> dict[str, str]:
    out = dict(defaults)
    for lang in LANGUAGES:
        name = f"voice_{lang}"
        if name not in table:
            continue
        value = table[name]
        if not isinstance(value, str):
            raise _fail(source, f"{where}.{name} must be a voice name")
        value = value.strip()
        if value == "" and allow_empty:
            out[lang] = ""
        elif not _VOICE.fullmatch(value):
            raise _fail(source, f"{where}.{name} is not a valid voice name")
        else:
            out[lang] = value
    return out


def parse_voice_config(data: dict[str, Any], source: str) -> VoiceConfig:
    _check_fields(
        source, "top level", data, {"enabled", "engine", "azure", "elevenlabs", "builtin"}
    )
    enabled = data.get("enabled", True)
    if not isinstance(enabled, bool):
        raise _fail(source, "enabled must be true or false")
    engine = data.get("engine", "auto")
    if engine not in ENGINES:
        raise _fail(source, f"engine must be one of {list(ENGINES)}")
    voice_fields = {f"voice_{lang}" for lang in LANGUAGES}

    azure = _check_fields(source, "azure", data.get("azure", {}), {"region"} | voice_fields)
    region = azure.get("region", "")
    if isinstance(region, str):
        # "UAE North" and "uae-north" mean "uaenorth".
        region = re.sub(r"[\s-]+", "", region).lower()
    if not isinstance(region, str) or (region and not _REGION.fullmatch(region)):
        raise _fail(source, "azure.region must be a region name such as 'uaenorth'")
    azure_voices = _voices(source, "azure", azure, DEFAULT_AZURE_VOICES, allow_empty=False)

    eleven = _check_fields(
        source, "elevenlabs", data.get("elevenlabs", {}), {"model"} | voice_fields
    )
    model = eleven.get("model", DEFAULT_ELEVENLABS_MODEL)
    if not isinstance(model, str) or not _VOICE.fullmatch(model):
        raise _fail(source, "elevenlabs.model must be a model id")
    eleven_voices = _voices(
        source, "elevenlabs", eleven, DEFAULT_ELEVENLABS_VOICES, allow_empty=True
    )

    builtin = _check_fields(source, "builtin", data.get("builtin", {}), voice_fields)
    builtin_voices = _voices(source, "builtin", builtin, {"en": "", "ar": ""}, allow_empty=True)

    return VoiceConfig(
        enabled=enabled,
        engine=engine,
        azure_region=region,
        azure_voices=azure_voices,
        elevenlabs_model=model,
        elevenlabs_voices=eleven_voices,
        builtin_voices=builtin_voices,
        source=source,
    )


def default_voice_config_path() -> Path:
    """``voice.toml`` beside the user's models config."""
    return default_config_path().with_name("voice.toml")


def voice_config_path() -> Path:
    if os.environ.get(CONFIG_ENV):
        return Path(os.environ[CONFIG_ENV])
    return default_voice_config_path()


def load_voice_config(path: Path | None = None) -> VoiceConfig:
    """The user's voice settings, or the defaults when there is no file yet."""
    path = path or voice_config_path()
    if not path.is_file():
        return VoiceConfig()
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except OSError as exc:
        raise AdapterError("config", f"{path}: cannot read ({exc.strerror})") from None
    except tomllib.TOMLDecodeError as exc:
        raise AdapterError("config", f"{path}: not valid TOML ({exc})") from None
    return parse_voice_config(data, str(path))


def to_toml(config: VoiceConfig) -> str:
    q = json.dumps  # JSON strings with ASCII escapes are valid TOML basic strings.
    lines = [
        "# iSensei voice settings, written by the settings screen.",
        "# Keys are never stored here: they live in the OS keychain.",
        "",
        f"enabled = {'true' if config.enabled else 'false'}",
        f"engine = {q(config.engine)}",
        "",
        "[azure]",
        f"region = {q(config.azure_region)}",
    ]
    lines += [f"voice_{lang} = {q(config.azure_voices[lang])}" for lang in LANGUAGES]
    lines += ["", "[elevenlabs]", f"model = {q(config.elevenlabs_model)}"]
    lines += [f"voice_{lang} = {q(config.elevenlabs_voices[lang])}" for lang in LANGUAGES]
    lines += ["", "[builtin]"]
    lines += [f"voice_{lang} = {q(config.builtin_voices[lang])}" for lang in LANGUAGES]
    return "\n".join(lines) + "\n"


def with_changes(config: VoiceConfig, changes: Any) -> VoiceConfig:
    """``config`` with the settings screen's changes applied, validated like a file.

    ``changes`` mirrors the file: ``enabled``, ``engine`` and the ``azure``,
    ``elevenlabs`` and ``builtin`` tables, each optional.
    """
    changes = _check_fields(
        "settings", "changes", changes, {"enabled", "engine", "azure", "elevenlabs", "builtin"}
    )
    data = tomllib.loads(to_toml(config))
    for name in ("enabled", "engine"):
        if name in changes:
            data[name] = changes[name]
    for table in ("azure", "elevenlabs", "builtin"):
        if table in changes:
            part = _check_fields("settings", table, changes[table], set(data[table]))
            data[table].update(part)
    return replace(parse_voice_config(data, "settings"), source=config.source)
