"""The one place the sidecar writes a file: the models config, when the user
changes a role in the settings screen. It holds provider and model names only;
API keys stay in the OS keychain. Screenshots are never written anywhere."""

from __future__ import annotations

import tomllib
from pathlib import Path

from isensei_sidecar.brain.config import ModelsConfig, parse_config, to_toml
from isensei_sidecar.brain.types import AdapterError


def save_config(config: ModelsConfig, path: Path) -> ModelsConfig:
    """Write ``config`` to ``path`` (atomically) and return it as loaded from there."""
    text = to_toml(config)
    loaded = parse_config(tomllib.loads(text), str(path))
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        tmp = path.with_name(path.name + ".tmp")
        tmp.write_text(text, encoding="utf-8")
        tmp.replace(path)
    except OSError as exc:
        raise AdapterError("config", f"{path}: cannot write ({exc.strerror})") from None
    return loaded
