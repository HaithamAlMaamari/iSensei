"""Where a team's how-to pages live, and keeping the search index current.

Pages are read from ``docs/`` in the user's iSensei data folder, plus any folders named
in ``ISENSEI_DOCS_DIRS`` (separated like ``PATH``), for example a git repo of the team's
docs. Subfolders are read too; hidden folders (``.git``) are not. A page that fails to
load is skipped and its problem reported; it never stops the others. The index lives in
memory only and is rebuilt when a page changes.
"""

from __future__ import annotations

import logging
import os
from dataclasses import dataclass, field
from pathlib import Path

from isensei_sidecar.brain.config import default_config_path
from isensei_sidecar.docs.pages import SUFFIXES, Page, PageError, Passage, load_page
from isensei_sidecar.docs.search import Index

log = logging.getLogger(__name__)

DIRS_ENV = "ISENSEI_DOCS_DIRS"
MAX_FILES = 2000
MAX_DEPTH = 6


def default_docs_dir() -> Path:
    """``docs/`` next to the models config (``%APPDATA%\\iSensei`` on Windows)."""
    return default_config_path().parent / "docs"


def docs_dirs() -> list[Path]:
    dirs = [default_docs_dir()]
    extra = os.environ.get(DIRS_ENV, "")
    dirs += [Path(p) for p in extra.split(os.pathsep) if p.strip()]
    return dirs


def _walk(root: Path, out: list[tuple[Path, Path]], depth: int = 0) -> None:
    if depth > MAX_DEPTH or len(out) >= MAX_FILES:
        return
    try:
        entries = sorted(root.iterdir())
    except OSError:
        return
    for p in entries:
        if p.name.startswith("."):
            continue
        if p.is_dir() and not p.is_symlink():
            _walk(p, out, depth + 1)
        elif p.suffix.casefold() in SUFFIXES and p.is_file():
            out.append((p, root))
        if len(out) >= MAX_FILES:
            return


def app_fits(apps: tuple[str, ...], process: str, module: str, app: str) -> bool:
    """A page names no app (it fits any), or names the app in front exactly: by module
    (``calc``), process name with or without its ending (``mspaint``), or app name.
    Never by the start of a name: ``calc`` must not fit ``CalculatorApp.exe``."""
    if not apps:
        return True
    proc = process.casefold()
    stem = proc.rsplit(".", 1)[0] if "." in proc else proc
    names = {module.casefold(), proc, stem, app.casefold().strip()} - {""}
    return any(a in names for a in apps)


@dataclass
class Library:
    dirs: list[Path] = field(default_factory=docs_dirs)
    _cache: dict[Path, tuple[tuple[int, int], Page | PageError]] = field(default_factory=dict)
    _index: Index = field(default_factory=Index)
    _key: tuple[tuple[str, int, int], ...] = ()

    def _files(self) -> list[tuple[Path, Path]]:
        """(file, the docs folder it is in), in a stable order."""
        out: list[tuple[Path, Path]] = []
        for d in self.dirs:
            start = len(out)
            _walk(d, out)
            out[start:] = [(p, d) for p, _ in out[start:]]
            if len(out) >= MAX_FILES:
                break
        return out[:MAX_FILES]

    def scan(self) -> tuple[list[Page], list[PageError]]:
        pages: list[Page] = []
        errors: list[PageError] = []
        key: list[tuple[str, int, int]] = []
        for path, root in self._files():
            try:
                st = path.stat()
            except OSError:
                continue
            stamp = (st.st_mtime_ns, st.st_size)
            cached = self._cache.get(path)
            if cached is None or cached[0] != stamp:
                try:
                    loaded: Page | PageError = load_page(path, root)
                except PageError as exc:
                    log.warning("docs: page skipped: %s", exc)
                    loaded = exc
                self._cache[path] = (stamp, loaded)
            item = self._cache[path][1]
            key.append((str(path), *stamp))
            if isinstance(item, PageError):
                errors.append(item)
            else:
                pages.append(item)
        if tuple(key) != self._key:
            self._key = tuple(key)
            # Two folders may hold the same relative path: number them apart.
            passages: list[Passage] = []
            seen: set[str] = set()
            for page in pages:
                for p in page.passages:
                    pid = p.id
                    n = 2
                    while pid in seen:
                        pid = f"{p.id}~{n}"
                        n += 1
                    seen.add(pid)
                    passages.append(p if pid == p.id else _renamed(p, pid))
            self._index = Index.build(tuple(passages))
        return pages, errors

    def index(self) -> Index:
        self.scan()
        return self._index

    def for_app(self, process: str, module: str = "", app: str = "") -> frozenset[str]:
        """Ids of the passages that fit the app in front."""
        idx = self.index()
        return frozenset(p.id for p in idx.passages if app_fits(p.apps, process, module, app))

    def writable_dir(self) -> Path:
        """The folder the main window shows for adding pages."""
        return self.dirs[0]


def _renamed(p: Passage, pid: str) -> Passage:
    return Passage(pid, p.page, p.section, p.text, p.file, p.apps)
