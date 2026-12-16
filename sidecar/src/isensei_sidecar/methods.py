"""The sidecar's JSON-RPC methods.

| Method          | Params                               | Result                                  |
| --------------- | ------------------------------------ | --------------------------------------- |
| `system.ping`   | none                                 | `{"version": str}`                      |
| `models.config` | none                                 | providers and roles, key names only     |
| `models.reload` | none                                 | same as `models.config`                 |
| `models.save`   | `{"roles": {...}, "local_only": bool}` | same as `models.config`, after saving |
| `models.ask`    | `{"roles": [str], "request": {...}}` | `{"results": {role: {"ok", ...}}}`      |
| `point.ask`     | question, snapshot, settings (WP4)   | the pointing decision                   |
| `keys.status`   | none                                 | `{key_name: bool}` for configured keys  |
| `keys.set`      | `{"name": str, "value": str}`        | `{}`, the value is never echoed/logged  |
| `keys.delete`   | `{"name": str}`                      | `{}`                                    |

App errors use code -32000 with `data.code` set to one of the adapter error codes.
"""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path
from typing import Any

from isensei_sidecar import __version__
from isensei_sidecar.brain import AdapterError, Brain, ModelsConfig, load_config
from isensei_sidecar.brain.config import config_path_for_saving, with_changes
from isensei_sidecar.brain.save import save_config
from isensei_sidecar.brain.types import parse_request
from isensei_sidecar.keys import KeyStore, KeyStoreError, TrialStore
from isensei_sidecar.point import PointRequest, RequestError, decide
from isensei_sidecar.rpc import APP_ERROR, INVALID_PARAMS, Handler, RpcError


def _app_error(exc: AdapterError) -> RpcError:
    return RpcError(APP_ERROR, exc.message, {"code": exc.code})


def build_methods(
    brain: Brain,
    keys: KeyStore,
    reload: Callable[[], ModelsConfig] = load_config,
    save_path: Callable[[], Path] = config_path_for_saving,
) -> dict[str, Handler]:
    async def ping(_: dict[str, Any]) -> dict[str, Any]:
        return {"version": __version__}

    async def models_config(_: dict[str, Any]) -> dict[str, Any]:
        return brain.config.summary()

    async def models_reload(_: dict[str, Any]) -> dict[str, Any]:
        try:
            brain.config = reload()
        except AdapterError as exc:
            raise _app_error(exc) from None
        return brain.config.summary()

    async def models_save(params: dict[str, Any]) -> dict[str, Any]:
        # The settings screen changes which model plays each role. Keys never pass here.
        roles = params.get("roles", {})
        local_only = params.get("local_only")
        if not isinstance(roles, dict):
            raise RpcError(INVALID_PARAMS, "'roles' must be an object")
        if local_only is not None and not isinstance(local_only, bool):
            raise RpcError(INVALID_PARAMS, "'local_only' must be true or false")
        if brain.config.source.startswith("invalid"):
            raise _app_error(
                AdapterError(
                    "config", f"fix or remove the models file first ({brain.config.source})"
                )
            )
        try:
            changed = with_changes(brain.config, roles, local_only)
            brain.config = save_config(changed, save_path())
        except AdapterError as exc:
            raise _app_error(exc) from None
        return brain.config.summary()

    async def models_ask(params: dict[str, Any]) -> dict[str, Any]:
        roles = params.get("roles")
        if not isinstance(roles, list) or not all(isinstance(r, str) for r in roles):
            raise RpcError(INVALID_PARAMS, "'roles' must be a list of role names")
        try:
            request = parse_request(params.get("request"))
            outcomes = await brain.ask_roles(roles, request)
        except AdapterError as exc:
            raise _app_error(exc) from None
        return {"results": {o.role: o.to_json() for o in outcomes}}

    async def point_ask(params: dict[str, Any]) -> dict[str, Any]:
        try:
            request = PointRequest.from_json(params)
        except RequestError as exc:
            raise RpcError(INVALID_PARAMS, str(exc)) from None
        return (await decide(brain, request)).to_json()

    def _name(params: dict[str, Any]) -> str:
        name = params.get("name")
        if not isinstance(name, str):
            raise RpcError(INVALID_PARAMS, "'name' must be a string")
        return name

    async def keys_status(_: dict[str, Any]) -> dict[str, bool]:
        names = sorted({p.key for p in brain.config.providers.values() if p.key})
        try:
            return {name: keys.get(name) is not None for name in names}
        except KeyStoreError as exc:
            raise RpcError(APP_ERROR, str(exc), {"code": "no_key"}) from None

    async def keys_set(params: dict[str, Any]) -> dict[str, Any]:
        value = params.get("value")
        if not isinstance(value, str):
            raise RpcError(INVALID_PARAMS, "'value' must be a string")
        try:
            keys.set(_name(params), value)
        except KeyStoreError as exc:
            raise RpcError(INVALID_PARAMS, str(exc)) from None
        return {}

    async def keys_test(params: dict[str, Any]) -> dict[str, Any]:
        # Try a pasted key on the roles that use it, without saving it, so a bad
        # paste never replaces a good saved key. Same reply shape as models.ask.
        value = params.get("value")
        roles = params.get("roles")
        if not isinstance(value, str):
            raise RpcError(INVALID_PARAMS, "'value' must be a string")
        if not isinstance(roles, list) or not all(isinstance(r, str) for r in roles):
            raise RpcError(INVALID_PARAMS, "'roles' must be a list of role names")
        try:
            trial = TrialStore(keys, _name(params), value)
        except KeyStoreError as exc:
            raise RpcError(INVALID_PARAMS, str(exc)) from None
        try:
            request = parse_request(params.get("request"))
            outcomes = await brain.with_keys(trial).ask_roles(roles, request)
        except AdapterError as exc:
            raise _app_error(exc) from None
        return {"results": {o.role: o.to_json() for o in outcomes}}

    async def keys_delete(params: dict[str, Any]) -> dict[str, Any]:
        try:
            keys.delete(_name(params))
        except KeyStoreError as exc:
            raise RpcError(INVALID_PARAMS, str(exc)) from None
        return {}

    return {
        "system.ping": ping,
        "models.config": models_config,
        "models.reload": models_reload,
        "models.save": models_save,
        "models.ask": models_ask,
        "point.ask": point_ask,
        "keys.status": keys_status,
        "keys.set": keys_set,
        "keys.test": keys_test,
        "keys.delete": keys_delete,
    }
