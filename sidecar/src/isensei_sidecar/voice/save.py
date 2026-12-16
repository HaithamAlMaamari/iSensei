"""The voice settings writer: on or off, engine, region and voice names only.
Keys stay in the OS keychain and audio is never written anywhere."""

from __future__ import annotations

import tomllib
from pathlib import Path

from isensei_sidecar.brain.types import AdapterError
from isensei_sidecar.voice.config import VoiceConfig, parse_voice_config, to_toml


def save_voice_config(config: VoiceConfig, path: Path) -> VoiceConfig:
    """Write ``config`` to ``path`` (atomically) and return it as loaded from there."""
    text = to_toml(config)
    loaded = parse_voice_config(tomllib.loads(text), str(path))
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        tmp = path.with_name(path.name + ".tmp")
        tmp.write_text(text, encoding="utf-8")
        tmp.replace(path)
    except OSError as exc:
        raise AdapterError("config", f"{path}: cannot write ({exc.strerror})") from None
    return loaded
