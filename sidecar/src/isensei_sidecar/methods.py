"""The sidecar's JSON-RPC methods.

| Method          | Params                               | Result                                  |
| --------------- | ------------------------------------ | --------------------------------------- |
| `system.ping`   | none                                 | `{"version": str}`                      |
| `models.config` | none                                 | providers and roles, key names only     |
| `models.reload` | none                                 | same as `models.config`                 |
| `models.save`   | `{"roles": {...}, "local_only": bool}` | same as `models.config`, after saving |
| `models.ask`    | `{"roles": [str], "request": {...}}` | `{"results": {role: {"ok", ...}}}`      |
| `models.connect` | none                                | `{}`, once connected to the providers   |
| `point.ask`     | question, snapshot, settings (WP4)   | the pointing decision (lesson first)    |
| `lessons.list`  | `{"process"?: str}`                  | lessons, load problems, save folder     |
| `docs.list`     | none                                 | how-to pages, load problems, folders    |
| `lessons.record.start`  | title, language, app, ui_language | `{"recording": true}`             |
| `lessons.record.step`   | action, target, keys, picture cut  | `{"steps": int}`                 |
| `lessons.record.finish` | `{"draft"?: bool}`                 | `{"id", "folder", "steps"}`      |
| `lessons.record.cancel` | none                               | `{"recording": false}`           |
| `keys.status`   | none                                 | `{key_name: bool}` for configured keys  |
| `keys.set`      | `{"name": str, "value": str}`        | `{}`, the value is never echoed/logged  |
| `keys.delete`   | `{"name": str}`                      | `{}`                                    |
| `voice.config`  | none                                 | voice settings, which keys are stored   |
| `voice.save`    | `{"changes": {...}}`                 | same as `voice.config`, after saving    |
| `voice.plan`    | `{"language": str}`                  | which voice would speak, no network     |
| `voice.speak`   | `{"text": str, "language": str}`     | audio (MP3, base64) or "use built-in"   |
| `voice.test`    | engine, text, language, changes, value | like `voice.speak`, raises on errors |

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
from isensei_sidecar.docs import Docs
from isensei_sidecar.keys import KeyStore, KeyStoreError, TrialStore
from isensei_sidecar.lessons import Lessons, Recorder, RecordError
from isensei_sidecar.point import PointRequest, RequestError, SizeAhead, decide
from isensei_sidecar.rpc import APP_ERROR, INVALID_PARAMS, Handler, RpcError
from isensei_sidecar.voice import Speaker, VoiceConfig
from isensei_sidecar.voice.config import voice_config_path
from isensei_sidecar.voice.config import with_changes as voice_with_changes
from isensei_sidecar.voice.save import save_voice_config


def _app_error(exc: AdapterError) -> RpcError:
    return RpcError(APP_ERROR, exc.message, {"code": exc.code})


def build_methods(
    brain: Brain,
    keys: KeyStore,
    reload: Callable[[], ModelsConfig] = load_config,
    save_path: Callable[[], Path] = config_path_for_saving,
    speaker: Speaker | None = None,
    voice_save_path: Callable[[], Path] = voice_config_path,
    lessons: Lessons | None = None,
    docs: Docs | None = None,
) -> dict[str, Handler]:
    voice = speaker or Speaker(VoiceConfig(), keys, lambda: brain.config.local_only)
    lessons = lessons if lessons is not None else Lessons()
    docs = docs if docs is not None else Docs()
    recorder = Recorder()
    ahead = SizeAhead()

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

    async def models_connect(_: dict[str, Any]) -> dict[str, Any]:
        # A question is likely soon. Sends no key and nothing about it.
        await brain.connect(["picker", "checker"])
        return {}

    async def point_ask(params: dict[str, Any]) -> dict[str, Any]:
        try:
            request = PointRequest.from_json(params)
        except RequestError as exc:
            raise RpcError(INVALID_PARAMS, str(exc)) from None
        # A recorded lesson answers first, then the team's docs; with neither, the
        # models answer from their own knowledge (labelled a best guess). A guide in
        # progress ("guide" in the params) stays with what its first step used.
        if request.guide is None:
            ahead.drop()  # another guide, or none
        answer = await lessons.answer(brain, request)
        if answer is None:
            answer = await docs.answer(brain, request)
        if answer is None:
            answer = await decide(brain, request, ahead)
            ahead.start(brain, request, answer)
        else:
            ahead.drop()
        return answer.to_json()

    async def lessons_list(params: dict[str, Any]) -> dict[str, Any]:
        process = params.get("process")
        found, errors = lessons.library.scan()
        if isinstance(process, str) and process:
            found = [x for x in found if x.process.casefold() == process.casefold()]
        return {
            "lessons": [
                {
                    "id": x.id,
                    "title": x.title,
                    "app": x.app_name,
                    "process": x.process,
                    "steps": len(x.steps),
                    "folder": str(x.folder) if x.folder else None,
                }
                for x in found
            ],
            "errors": [str(e) for e in errors],
            "folder": str(lessons.library.writable_dir()),
        }

    async def docs_list(_: dict[str, Any]) -> dict[str, Any]:
        pages, errors = docs.library.scan()
        return {
            "pages": [
                {
                    "file": p.file,
                    "title": p.title,
                    "apps": list(p.apps),
                    "passages": len(p.passages),
                }
                for p in pages
            ],
            "errors": [str(e) for e in errors],
            "folder": str(docs.library.writable_dir()),
            "folders": [str(d) for d in docs.library.dirs],
        }

    def _recording(fn: Callable[[dict[str, Any]], dict[str, Any]]) -> Handler:
        async def handler(params: dict[str, Any]) -> dict[str, Any]:
            try:
                return fn(params)
            except RecordError as exc:
                raise RpcError(INVALID_PARAMS, str(exc)) from None

        return handler

    async def record_finish(params: dict[str, Any]) -> dict[str, Any]:
        draft = params.get("draft", True)
        if not isinstance(draft, bool):
            raise RpcError(INVALID_PARAMS, "'draft' must be true or false")
        try:
            return await recorder.finish(
                brain, "picker", lessons.library.writable_dir(), draft=draft
            )
        except RecordError as exc:
            raise RpcError(INVALID_PARAMS, str(exc)) from None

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

    async def voice_config(_: dict[str, Any]) -> dict[str, Any]:
        return {
            **voice.config.summary(),
            "stored": voice.stored_keys(),
            "local_only": brain.config.local_only,
        }

    async def voice_save(params: dict[str, Any]) -> dict[str, Any]:
        if voice.config.source.startswith("invalid"):
            raise _app_error(
                AdapterError(
                    "config", f"fix or remove the voice file first ({voice.config.source})"
                )
            )
        try:
            changed = voice_with_changes(voice.config, params.get("changes", {}))
            voice.config = save_voice_config(changed, voice_save_path())
        except AdapterError as exc:
            raise _app_error(exc) from None
        return await voice_config({})

    def _text(params: dict[str, Any]) -> tuple[str, str | None]:
        text, language = params.get("text"), params.get("language")
        if not isinstance(text, str):
            raise RpcError(INVALID_PARAMS, "'text' must be a string")
        if language is not None and not isinstance(language, str):
            raise RpcError(INVALID_PARAMS, "'language' must be a string")
        return text, language

    async def voice_plan(params: dict[str, Any]) -> dict[str, Any]:
        language = params.get("language")
        if language is not None and not isinstance(language, str):
            raise RpcError(INVALID_PARAMS, "'language' must be a string")
        return voice.plan(language)

    async def voice_speak(params: dict[str, Any]) -> dict[str, Any]:
        return await voice.speak(*_text(params))

    async def voice_test(params: dict[str, Any]) -> dict[str, Any]:
        text, language = _text(params)
        engine, value, changes = params.get("engine"), params.get("value"), params.get("changes")
        if not isinstance(engine, str):
            raise RpcError(INVALID_PARAMS, "'engine' must be a string")
        if value is not None and not isinstance(value, str):
            raise RpcError(INVALID_PARAMS, "'value' must be a string")
        if changes is not None and not isinstance(changes, dict):
            raise RpcError(INVALID_PARAMS, "'changes' must be an object")
        try:
            return await voice.test(engine, text, language, changes, value)
        except AdapterError as exc:
            raise _app_error(exc) from None

    return {
        "system.ping": ping,
        "models.config": models_config,
        "models.reload": models_reload,
        "models.save": models_save,
        "models.ask": models_ask,
        "models.connect": models_connect,
        "point.ask": point_ask,
        "lessons.list": lessons_list,
        "docs.list": docs_list,
        "lessons.record.start": _recording(recorder.start),
        "lessons.record.step": _recording(recorder.add),
        "lessons.record.finish": record_finish,
        "lessons.record.cancel": _recording(lambda _: recorder.cancel()),
        "keys.status": keys_status,
        "keys.set": keys_set,
        "keys.test": keys_test,
        "keys.delete": keys_delete,
        "voice.config": voice_config,
        "voice.save": voice_save,
        "voice.plan": voice_plan,
        "voice.speak": voice_speak,
        "voice.test": voice_test,
    }
