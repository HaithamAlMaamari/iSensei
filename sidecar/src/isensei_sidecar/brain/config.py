"""Models config: which providers exist and which model plays each role.

A plain TOML file. Unknown fields are rejected, so an API key pasted into the
file by mistake fails loudly instead of being read from disk.

``[privacy] local_only = true`` (or ``ISENSEI_LOCAL_ONLY=1``) lets only models on
this machine be called. The environment variable can turn it on, never off.
"""

from __future__ import annotations

import json
import os
import re
import sys
import tomllib
from dataclasses import dataclass
from importlib import resources
from pathlib import Path
from typing import Any, Literal

from isensei_sidecar.brain.types import AdapterError
from isensei_sidecar.keys import KeyStoreError, check_name
from isensei_sidecar.privacy import is_local_url

ProviderKind = Literal["openai", "anthropic", "gemini"]
Effort = Literal["low", "medium", "high", "xhigh", "max"]

CONFIG_ENV = "ISENSEI_MODELS_CONFIG"
LOCAL_ONLY_ENV = "ISENSEI_LOCAL_ONLY"

_PROVIDER_FIELDS = {"kind", "base_url", "key", "timeout_s"}
_PRIVACY_FIELDS = {"local_only"}
_ROLE_FIELDS = {"provider", "model", "max_tokens", "temperature", "effort", "timeout_s"}


@dataclass(frozen=True)
class ProviderConfig:
    id: str
    kind: ProviderKind
    base_url: str | None = None
    key: str | None = None  # keychain entry name; None means no key (local server)
    timeout_s: float = 60.0

    @property
    def is_local(self) -> bool:
        """A server on this machine. Hosts are parsed, not prefix-matched."""
        return is_local_url(self.base_url)


@dataclass(frozen=True)
class RoleConfig:
    name: str
    provider: str
    model: str
    max_tokens: int = 2048
    temperature: float | None = None  # ignored by providers that reject it (Anthropic)
    effort: Effort | None = None  # Anthropic `output_config.effort`; OpenAI `reasoning_effort`
    timeout_s: float | None = None  # None: the provider's timeout


def can_think_less(role: RoleConfig | None) -> bool:
    """A request may ask this role to think less (``ChatRequest.light``): Gemini 3 models,
    unless the person set an effort. Older Gemini models reject the setting."""
    return role is not None and role.effort is None and role.model.startswith("gemini-3")


@dataclass(frozen=True)
class ModelsConfig:
    providers: dict[str, ProviderConfig]
    roles: dict[str, RoleConfig]
    source: str
    local_only: bool = False  # only models on this machine may be called

    def role(self, name: str) -> tuple[RoleConfig, ProviderConfig]:
        role = self.roles.get(name)
        if role is None:
            raise AdapterError("config", f"no model is set for role '{name}'")
        return role, self.providers[role.provider]

    def kinds_in_use(self) -> list[str]:
        """The provider families that a question may call, the picker's first."""
        roles = sorted(self.roles.values(), key=lambda r: r.name != "picker")
        used = [self.providers[r.provider] for r in roles]
        return list(dict.fromkeys(p.kind for p in used if p.is_local or not self.local_only))

    def summary(self) -> dict[str, Any]:
        """What the app may show: no secrets here, only key names."""
        return {
            "source": self.source,
            "local_only": self.local_only,
            "providers": {
                p.id: {"kind": p.kind, "base_url": p.base_url, "key": p.key, "local": p.is_local}
                for p in self.providers.values()
            },
            "roles": {
                r.name: {"provider": r.provider, "model": r.model, "effort": r.effort}
                for r in self.roles.values()
            },
        }


def _fail(source: str, message: str) -> AdapterError:
    return AdapterError("config", f"{source}: {message}")


def _check_fields(source: str, where: str, table: dict[str, Any], allowed: set[str]) -> None:
    unknown = sorted(set(table) - allowed)
    if unknown:
        raise _fail(source, f"{where} has unknown field(s) {unknown}; allowed: {sorted(allowed)}")


def _positive_int(source: str, where: str, value: Any) -> int:
    if not isinstance(value, int) or isinstance(value, bool) or value < 1:
        raise _fail(source, f"{where} must be a positive whole number")
    return value


def _positive_float(source: str, where: str, value: Any) -> float:
    if not isinstance(value, int | float) or isinstance(value, bool) or value <= 0:
        raise _fail(source, f"{where} must be a positive number")
    return float(value)


def parse_config(data: dict[str, Any], source: str) -> ModelsConfig:
    _check_fields(source, "top level", data, {"providers", "roles", "privacy"})
    privacy = data.get("privacy") or {}
    if not isinstance(privacy, dict):
        raise _fail(source, "privacy must be a table")
    _check_fields(source, "privacy", privacy, _PRIVACY_FIELDS)
    local_only = privacy.get("local_only", False)
    if not isinstance(local_only, bool):
        raise _fail(source, "privacy.local_only must be true or false")
    providers: dict[str, ProviderConfig] = {}
    for pid, table in (data.get("providers") or {}).items():
        where = f"providers.{pid}"
        if not isinstance(table, dict):
            raise _fail(source, f"{where} must be a table")
        _check_fields(source, where, table, _PROVIDER_FIELDS)
        kind = table.get("kind")
        if kind not in ("openai", "anthropic", "gemini"):
            raise _fail(source, f"{where}.kind must be 'openai', 'anthropic' or 'gemini'")
        base_url = table.get("base_url")
        if base_url is not None and (
            not isinstance(base_url, str) or not base_url.startswith(("https://", "http://"))
        ):
            raise _fail(source, f"{where}.base_url must be an http(s) URL")
        if (
            isinstance(base_url, str)
            and base_url.startswith("http://")
            and not ProviderConfig(pid, kind, base_url).is_local
        ):
            raise _fail(source, f"{where}.base_url: plain http is only allowed for localhost")
        key = table.get("key")
        if key is not None:
            if not isinstance(key, str):
                raise _fail(source, f"{where}.key must be a keychain entry name")
            try:
                check_name(key)
            except KeyStoreError as exc:
                raise _fail(source, f"{where}.key: {exc}") from None
        if key is None and kind != "openai":
            raise _fail(source, f"{where} needs a 'key' (keychain entry name)")
        timeout = _positive_float(source, f"{where}.timeout_s", table.get("timeout_s", 60.0))
        providers[pid] = ProviderConfig(pid, kind, base_url, key, timeout)

    roles: dict[str, RoleConfig] = {}
    for name, table in (data.get("roles") or {}).items():
        where = f"roles.{name}"
        if not isinstance(table, dict):
            raise _fail(source, f"{where} must be a table")
        _check_fields(source, where, table, _ROLE_FIELDS)
        provider, model = table.get("provider"), table.get("model")
        if provider not in providers:
            raise _fail(source, f"{where}.provider '{provider}' is not a configured provider")
        if not isinstance(model, str) or not model:
            raise _fail(source, f"{where}.model must be a model name")
        max_tokens = _positive_int(source, f"{where}.max_tokens", table.get("max_tokens", 2048))
        temperature = table.get("temperature")
        if temperature is not None and (
            not isinstance(temperature, int | float) or not 0 <= temperature <= 2
        ):
            raise _fail(source, f"{where}.temperature must be between 0 and 2")
        effort = table.get("effort")
        if effort is not None and effort not in ("low", "medium", "high", "xhigh", "max"):
            raise _fail(source, f"{where}.effort must be low, medium, high, xhigh or max")
        raw_timeout = table.get("timeout_s")
        role_timeout = (
            None
            if raw_timeout is None
            else _positive_float(source, f"{where}.timeout_s", raw_timeout)
        )
        roles[name] = RoleConfig(
            name=name,
            provider=provider,
            model=model,
            max_tokens=max_tokens,
            temperature=None if temperature is None else float(temperature),
            effort=effort,
            timeout_s=role_timeout,
        )
    return ModelsConfig(
        providers=providers, roles=roles, source=source, local_only=local_only or env_local_only()
    )


def env_local_only() -> bool:
    """``ISENSEI_LOCAL_ONLY`` set to 1/true/yes/on forces local-only mode."""
    return os.environ.get(LOCAL_ONLY_ENV, "").strip().lower() in ("1", "true", "yes", "on")


def default_config_path() -> Path:
    """Where the user's models config lives. Only names and URLs, never keys."""
    if sys.platform == "win32":
        base = Path(os.environ.get("APPDATA") or Path.home() / "AppData" / "Roaming")
        return base / "iSensei" / "models.toml"
    if sys.platform == "darwin":
        return Path.home() / "Library" / "Application Support" / "iSensei" / "models.toml"
    base = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")
    return base / "isensei" / "models.toml"


def builtin_config() -> ModelsConfig:
    text = resources.files("isensei_sidecar.brain").joinpath("default_models.toml")
    return parse_config(tomllib.loads(text.read_text(encoding="utf-8")), "built-in defaults")


def read_toml(path: Path) -> dict[str, Any]:
    """A settings file. Notepad may put a byte order mark before the text (utf-8-sig)."""
    try:
        return tomllib.loads(path.read_text(encoding="utf-8-sig"))
    except OSError as exc:
        raise AdapterError("config", f"{path}: cannot read ({exc.strerror})") from None
    except UnicodeDecodeError:
        raise AdapterError("config", f"{path}: not saved as UTF-8") from None
    except tomllib.TOMLDecodeError as exc:
        raise AdapterError("config", f"{path}: not valid TOML ({exc})") from None


def load_config(path: Path | None = None) -> ModelsConfig:
    """Load the models config: explicit path, then ``ISENSEI_MODELS_CONFIG``, then the
    user's config file if it exists, then the built-in defaults."""
    if path is None and os.environ.get(CONFIG_ENV):
        path = Path(os.environ[CONFIG_ENV])
    if path is None and default_config_path().is_file():
        path = default_config_path()
    if path is None:
        return builtin_config()
    return parse_config(read_toml(path), str(path))


def config_path_for_saving() -> Path:
    """Where the settings screen writes: the file named by ``ISENSEI_MODELS_CONFIG``
    if set, else the user's models config path."""
    if os.environ.get(CONFIG_ENV):
        return Path(os.environ[CONFIG_ENV])
    return default_config_path()


_BARE_KEY = re.compile(r"^[A-Za-z0-9_-]+$")


def _toml_key(key: str) -> str:
    return key if _BARE_KEY.fullmatch(key) else json.dumps(key)


def _toml_value(value: str | int | float | bool) -> str:
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, int | float):
        return repr(value)
    # JSON strings with ASCII escapes are valid TOML basic strings.
    return json.dumps(value)


def to_toml(config: ModelsConfig) -> str:
    """Write a config back out as TOML. ``parse_config`` reads it back unchanged."""
    lines = [
        "# iSensei models config, written by the settings screen.",
        "# API keys are never stored here: `key` is the NAME of a key in the OS keychain.",
        "",
        "[privacy]",
        f"local_only = {_toml_value(config.local_only)}",
    ]
    for p in config.providers.values():
        lines += ["", f"[providers.{_toml_key(p.id)}]", f"kind = {_toml_value(p.kind)}"]
        if p.base_url is not None:
            lines.append(f"base_url = {_toml_value(p.base_url)}")
        if p.key is not None:
            lines.append(f"key = {_toml_value(p.key)}")
        lines.append(f"timeout_s = {_toml_value(p.timeout_s)}")
    for r in config.roles.values():
        lines += [
            "",
            f"[roles.{_toml_key(r.name)}]",
            f"provider = {_toml_value(r.provider)}",
            f"model = {_toml_value(r.model)}",
            f"max_tokens = {_toml_value(r.max_tokens)}",
        ]
        if r.temperature is not None:
            lines.append(f"temperature = {_toml_value(r.temperature)}")
        if r.effort is not None:
            lines.append(f"effort = {_toml_value(r.effort)}")
        if r.timeout_s is not None:
            lines.append(f"timeout_s = {_toml_value(r.timeout_s)}")
    return "\n".join(lines) + "\n"


def with_changes(
    config: ModelsConfig, roles: dict[str, Any], local_only: bool | None
) -> ModelsConfig:
    """A copy of ``config`` with some roles changed (provider, model, effort) and,
    optionally, local-only mode set. Other role settings are kept. The result is
    validated the same way a file is."""
    data = tomllib.loads(to_toml(config))
    if local_only is not None:
        data["privacy"]["local_only"] = local_only
    table = data.setdefault("roles", {})
    for name, change in roles.items():
        if not isinstance(change, dict):
            raise _fail("settings", f"roles.{name} must be a table")
        _check_fields("settings", f"roles.{name}", change, {"provider", "model", "effort"})
        role = table.setdefault(name, {})
        for field in ("provider", "model"):
            if field in change:
                role[field] = change[field].strip() if isinstance(change[field], str) else None
        if "effort" in change:
            if change["effort"] in (None, ""):
                role.pop("effort", None)
            else:
                role["effort"] = change["effort"]
    return parse_config(data, "settings")
