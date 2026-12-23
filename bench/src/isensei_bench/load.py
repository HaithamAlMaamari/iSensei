"""Read the test set from plain files under ``bench/pointing/``.

Layout::

    targets/<app>.toml            controls, by type and name per UI language
    states/<app>.toml             screen states and how to reach them by hand
    items/<app>/<state>.<lang>.toml   questions
    screens/<app>/<state>.<ui>/   screen.toml, dump.json (WP2 see_dump), image.png
    lessons/<app>/<id>/lesson.toml    recorded lessons checked against the screens
"""

from __future__ import annotations

import json
import tomllib
from collections.abc import Iterable
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, cast

from isensei_bench.model import (
    KINDS,
    LANGS,
    RISKS,
    Item,
    Kind,
    Lang,
    Risk,
    Screen,
    State,
    Target,
)

DATA_DIR = Path(__file__).resolve().parents[2] / "pointing"


class DataError(Exception):
    """The test set files are malformed."""


@dataclass
class TestSet:
    __test__ = False  # not a pytest class

    root: Path
    targets: dict[tuple[str, str], Target] = field(default_factory=dict)  # (app, id)
    states: dict[tuple[str, str], State] = field(default_factory=dict)  # (app, id)
    items: list[Item] = field(default_factory=list)
    screens: dict[tuple[str, str, str], Screen] = field(default_factory=dict)  # (app, state, ui)
    apps: dict[str, str] = field(default_factory=dict)  # app id -> display name
    demo_apps: set[str] = field(default_factory=set)  # apps the pass bar applies to
    _by_id: dict[str, Item] = field(default_factory=dict, repr=False, compare=False)

    def item(self, iid: str) -> Item | None:
        if len(self._by_id) != len(self.items):
            self._by_id = {it.id: it for it in self.items}
        return self._by_id.get(iid)

    def screen_for(self, item: Item, ui: str) -> Screen | None:
        return self.screens.get((item.app, item.state, ui))

    def target(self, app: str, tid: str) -> Target:
        return self.targets[(app, tid)]


def _read_toml(path: Path) -> dict[str, Any]:
    try:
        with path.open("rb") as f:
            return tomllib.load(f)
    except tomllib.TOMLDecodeError as exc:
        raise DataError(f"{path}: {exc}") from None


def _str_tuple(value: Any, where: str) -> tuple[str, ...]:
    if value is None:
        return ()
    if isinstance(value, str):
        return (value,)
    if isinstance(value, list) and all(isinstance(v, str) for v in value):
        return tuple(value)
    raise DataError(f"{where} must be a string or a list of strings")


def _check_fields(table: dict[str, Any], allowed: set[str], where: str) -> None:
    unknown = sorted(set(table) - allowed)
    if unknown:
        raise DataError(f"{where}: unknown field(s) {unknown}")


def load_targets(path: Path) -> tuple[str, str, bool, dict[str, Target]]:
    data = _read_toml(path)
    _check_fields(data, {"app", "name", "demo", "targets"}, str(path))
    app = data.get("app")
    if not isinstance(app, str) or app != path.stem:
        raise DataError(f"{path}: 'app' must equal the file name ({path.stem})")
    out: dict[str, Target] = {}
    for tid, t in (data.get("targets") or {}).items():
        where = f"{path}: targets.{tid}"
        if not isinstance(t, dict):
            raise DataError(f"{where} must be a table")
        _check_fields(
            t,
            {
                "types",
                "en",
                "ar",
                "in_en",
                "in_ar",
                "section_en",
                "section_ar",
                "automation_id",
                "where",
                "note",
            },
            where,
        )
        names: dict[str, tuple[str, ...]] = {
            lang: _str_tuple(t.get(lang), f"{where}.{lang}") for lang in LANGS
        }
        if not t.get("automation_id") and not any(names.values()):
            raise DataError(f"{where} needs names (en/ar) or an automation_id")
        containers: dict[str, tuple[str, ...]] = {
            lang: _str_tuple(t.get(f"in_{lang}"), f"{where}.in_{lang}")
            for lang in LANGS
            if t.get(f"in_{lang}")
        }
        section: dict[str, tuple[str, ...]] = {
            lang: _str_tuple(t.get(f"section_{lang}"), f"{where}.section_{lang}")
            for lang in LANGS
            if t.get(f"section_{lang}")
        }
        out[tid] = Target(
            app=app,
            id=tid,
            types=_str_tuple(t.get("types"), f"{where}.types"),
            names=names,
            containers=containers,
            automation_id=str(t.get("automation_id") or ""),
            section=section,
            where=str(t.get("where") or ""),
            note=str(t.get("note") or ""),
        )
    return app, str(data.get("name") or app), bool(data.get("demo", False)), out


def load_states(path: Path) -> dict[str, State]:
    data = _read_toml(path)
    _check_fields(data, {"app", "processes", "states"}, str(path))
    app = data.get("app")
    if app != path.stem:
        raise DataError(f"{path}: 'app' must equal the file name ({path.stem})")
    processes = _str_tuple(data.get("processes"), f"{path}: processes")
    out: dict[str, State] = {}
    for sid, s in (data.get("states") or {}).items():
        where = f"{path}: states.{sid}"
        if not isinstance(s, dict):
            raise DataError(f"{where} must be a table")
        _check_fields(s, {"title", "setup", "opened_by"}, where)
        out[sid] = State(
            app=app,
            id=sid,
            title=str(s.get("title") or sid),
            setup=_str_tuple(s.get("setup"), f"{where}.setup"),
            processes=processes,
            opened_by=_str_tuple(s.get("opened_by", []), f"{where}.opened_by"),
        )
    return out


def load_items(path: Path) -> list[Item]:
    data = _read_toml(path)
    where0 = str(path)
    _check_fields(data, {"app", "state", "lang", "ui", "items"}, where0)
    app, state, lang = data.get("app"), data.get("state"), data.get("lang")
    if not isinstance(app, str) or not isinstance(state, str):
        raise DataError(f"{where0}: needs 'app' and 'state'")
    if lang not in LANGS:
        raise DataError(f"{where0}: 'lang' must be one of {LANGS}")
    expected_name = f"{state}.{lang}.toml"
    if path.name != expected_name or path.parent.name != app:
        raise DataError(f"{where0}: file must be items/{app}/{expected_name}")
    default_ui = _str_tuple(data.get("ui"), f"{where0}: ui") or (lang,)
    out: list[Item] = []
    for i, it in enumerate(data.get("items") or []):
        where = f"{where0}: items[{i}]"
        if not isinstance(it, dict):
            raise DataError(f"{where} must be a table")
        _check_fields(it, {"id", "q", "targets", "none", "kind", "ui", "risk", "note"}, where)
        iid, q = it.get("id"), it.get("q")
        if not isinstance(iid, str) or not iid:
            raise DataError(f"{where}: needs an 'id'")
        if not isinstance(q, str) or not q.strip():
            raise DataError(f"{where} ({iid}): needs a question 'q'")
        targets = _str_tuple(it.get("targets"), f"{where}.targets")
        none = bool(it.get("none", False))
        if none == bool(targets):
            raise DataError(f"{where} ({iid}): give either 'targets' or 'none = true'")
        kind = it.get("kind") or ("none" if none else "task")
        if kind not in KINDS:
            raise DataError(f"{where} ({iid}): kind must be one of {KINDS}")
        if (kind == "none") != none:
            raise DataError(f"{where} ({iid}): kind 'none' goes with none = true, and only then")
        ui = _str_tuple(it.get("ui"), f"{where}.ui") or default_ui
        if any(u not in LANGS for u in ui):
            raise DataError(f"{where} ({iid}): ui must be in {LANGS}")
        risk = it.get("risk")
        if risk is not None and risk not in RISKS:
            raise DataError(f"{where} ({iid}): risk must be one of {RISKS}")
        out.append(
            Item(
                id=iid,
                app=app,
                state=state,
                lang=cast(Lang, lang),
                question=q.strip(),
                targets=targets,
                kind=cast(Kind, kind),
                ui=cast(tuple[Lang, ...], ui),
                risk=cast(Risk | None, risk),
                note=str(it.get("note") or ""),
                source=str(path),
            )
        )
    return out


def load_screen(path: Path, synthetic: bool = False) -> Screen:
    """Read one captured screen folder: ``screen.toml``, ``dump.json``, ``image.png``."""
    meta = _read_toml(path / "screen.toml")
    app, state, ui = meta.get("app"), meta.get("state"), meta.get("ui")
    if not isinstance(app, str) or not isinstance(state, str) or ui not in LANGS:
        raise DataError(f"{path}/screen.toml needs app, state and ui ({LANGS})")
    if path.name != f"{state}.{ui}":
        raise DataError(f"{path}: folder must be named {state}.{ui}")
    try:
        dump = json.loads((path / "dump.json").read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        raise DataError(f"{path}/dump.json: {exc}") from None
    if not isinstance(dump, dict) or not isinstance(dump.get("candidates"), list):
        raise DataError(f"{path}/dump.json is not a WP2 see_dump file")
    image_path = path / "image.png"
    image = image_path.read_bytes() if image_path.is_file() else None
    return Screen(
        app=app,
        state=state,
        ui=cast(Lang, ui),
        path=path,
        meta=meta,
        dump=dump,
        image_png=image,
        synthetic=synthetic or bool(meta.get("synthetic", False)),
    )


def _screen_dirs(root: Path) -> Iterable[Path]:
    if not root.is_dir():
        return []
    return sorted(p.parent for p in root.glob("*/*/screen.toml"))


def load_testset(root: Path | None = None, screens_root: Path | None = None) -> TestSet:
    """Load everything. ``screens_root`` overrides where captured screens are read from."""
    root = root or DATA_DIR
    ts = TestSet(root=root)
    for path in sorted((root / "targets").glob("*.toml")):
        app, name, demo, targets = load_targets(path)
        ts.apps[app] = name
        if demo:
            ts.demo_apps.add(app)
        for tid, t in targets.items():
            ts.targets[(app, tid)] = t
    for path in sorted((root / "states").glob("*.toml")):
        for sid, st in load_states(path).items():
            ts.states[(st.app, sid)] = st
    for path in sorted((root / "items").glob("*/*.toml")):
        ts.items.extend(load_items(path))
    for d in _screen_dirs(screens_root or root / "screens"):
        sc = load_screen(d)
        ts.screens[(sc.app, sc.state, sc.ui)] = sc
    return ts
