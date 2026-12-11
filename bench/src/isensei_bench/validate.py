"""Check the test set files: CI runs this on every pull request."""

from __future__ import annotations

import re
from collections import Counter
from dataclasses import dataclass, field

from isensei_bench.load import TestSet
from isensei_bench.match import normalise, resolve

ARABIC_LETTER = re.compile("[ء-ي]")
ARABIC_INDIC_DIGIT = re.compile("[٠-٩۰-۹]")
PNG_MAGIC = b"\x89PNG\r\n\x1a\n"
DUMP_SCHEMA = "isensei.see.dump/1"


@dataclass
class Findings:
    errors: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)

    @property
    def ok(self) -> bool:
        return not self.errors


def validate(ts: TestSet) -> Findings:
    f = Findings()
    ids = Counter(i.id for i in ts.items)
    for iid, count in ids.items():
        if count > 1:
            f.errors.append(f"item id {iid} is used {count} times")

    seen_q: dict[tuple[str, str, str], str] = {}
    key: tuple[str, str, str]
    for it in ts.items:
        where = f"{it.id} ({it.source})"
        if (it.app, it.state) not in ts.states:
            f.errors.append(f"{where}: unknown state {it.app}/{it.state}")
        if it.app not in ts.apps:
            f.errors.append(f"{where}: no target catalogue for app {it.app}")
        for tid in it.targets:
            t = ts.targets.get((it.app, tid))
            if t is None:
                f.errors.append(f"{where}: unknown target {tid}")
                continue
            for ui in it.ui:
                if not t.automation_id and not t.names.get(ui):
                    f.errors.append(
                        f"{where}: target {tid} has no {ui} name, but the item runs on a {ui} UI"
                    )
        if ARABIC_INDIC_DIGIT.search(it.question):
            f.errors.append(f"{where}: use Western digits (1, 2, 3), not Arabic-Indic digits")
        has_ar = bool(ARABIC_LETTER.search(it.question))
        if it.lang == "ar" and not has_ar:
            f.errors.append(f"{where}: Arabic item has no Arabic letters")
        if it.lang == "en" and has_ar:
            f.errors.append(f"{where}: English item contains Arabic letters")
        key = (it.app, it.state, normalise(it.question))
        if key in seen_q:
            f.errors.append(f"{where}: same question as {seen_q[key]}")
        seen_q[key] = it.id

    for (app, tid), t in ts.targets.items():
        for lang, names in t.names.items():
            for n in names:
                if ARABIC_INDIC_DIGIT.search(n):
                    f.errors.append(f"target {app}.{tid}: use Western digits in {n!r}")
                if lang == "ar" and n and not ARABIC_LETTER.search(n) and not n.isascii():
                    f.warnings.append(
                        f"target {app}.{tid}: Arabic name {n!r} has no Arabic letters"
                    )

    used = {(i.app, t) for i in ts.items for t in i.targets}
    for app_id, tid in sorted(set(ts.targets) - used):
        f.warnings.append(f"target {app_id}.{tid} is not used by any item")

    for (app, state, ui_lang), s in ts.screens.items():
        where = f"screen {s.key}"
        st = ts.states.get((app, state))
        if st is None:
            f.errors.append(f"{where}: unknown state")
            continue
        if s.dump.get("schema") != DUMP_SCHEMA:
            f.errors.append(f"{where}: dump.json schema is not {DUMP_SCHEMA}")
        window = s.dump.get("window") or {}
        proc = str(window.get("process_name") or "")
        if not s.synthetic and st.processes and proc not in st.processes:
            f.errors.append(f"{where}: window belongs to {proc!r}, expected one of {st.processes}")
        if window.get("handle") or window.get("process_id"):
            f.errors.append(
                f"{where}: dump.json still has the window handle or process id; re-run capture"
            )
        if s.image_png is not None and not s.image_png.startswith(PNG_MAGIC):
            f.errors.append(f"{where}: image.png is not a PNG")
        if s.image_png is None and not s.synthetic:
            f.warnings.append(f"{where}: no image.png (models will see the mark list only)")
        if str(s.dump.get("status")) not in ("ok", "text_only"):
            f.errors.append(f"{where}: captured with status {s.dump.get('status')!r}")
        for it in ts.items:
            if it.app != app or it.state != state or ui_lang not in it.ui or not it.targets:
                continue
            if not any(
                resolve(ts.targets[(app, t)], s) for t in it.targets if (app, t) in ts.targets
            ):
                f.warnings.append(
                    f"{where}: {it.id} has no target on this screen ({', '.join(it.targets)})"
                )
    return f
