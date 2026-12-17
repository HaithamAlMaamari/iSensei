"""A team's how-to pages, read as plain text and cut into passages.

Supported files: Markdown (``.md``), plain text (``.txt``) and HTML (``.html``,
``.htm``, for example a help page saved from a browser). A page is cut at its headings,
so a passage is usually one task; long sections are cut again between paragraphs.

A Markdown or text page may start with a short header saying which app it is for:

    ---
    title: Freeze the top row
    app: calc
    ---

An HTML page says it with ``<meta name="app" content="calc">``. A page that names no
app is offered for every app.

Nothing is ever written next to the pages.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from html.parser import HTMLParser
from pathlib import Path

SUFFIXES = frozenset({".md", ".markdown", ".txt", ".html", ".htm"})
MAX_FILE_BYTES = 2 * 1024 * 1024
MAX_PASSAGE_CHARS = 1500
MAX_TITLE = 120
MAX_APPS = 8


class PageError(ValueError):
    """A page that cannot be used. The message names the file and the problem."""


@dataclass(frozen=True)
class Passage:
    """One piece of a page, about one task. ``id`` is unique across the library."""

    id: str
    page: str  # the page's title
    section: str  # the heading this passage sits under, or "" for the page's start
    text: str
    file: str  # path inside its docs folder, with forward slashes
    apps: tuple[str, ...] = ()  # empty: any app


@dataclass(frozen=True)
class Page:
    file: str
    title: str
    apps: tuple[str, ...]
    passages: tuple[Passage, ...]


# ----------------------------------------------------------------- reading


def _header(text: str) -> tuple[dict[str, str], str]:
    """``---`` header lines (``key: value``) at the very top, and the rest."""
    lines = text.split("\n")
    if not lines or lines[0].strip() != "---":
        return {}, text
    for end in range(1, min(len(lines), 30)):
        if lines[end].strip() == "---":
            meta: dict[str, str] = {}
            for line in lines[1:end]:
                key, sep, value = line.partition(":")
                if sep and key.strip():
                    meta[key.strip().casefold()] = value.strip().strip("\"'")
            return meta, "\n".join(lines[end + 1 :])
    return {}, text


def _apps(value: str) -> tuple[str, ...]:
    out = []
    for part in re.split(r"[,\s]+", value.strip().strip("[]")):
        part = part.strip().strip("\"'").casefold()
        if part and part not in out:
            out.append(part)
    return tuple(out[:MAX_APPS])


_MD_HEADING = re.compile(r"^(#{1,4})\s+(.+?)\s*#*\s*$")
_MD_MARKUP = re.compile(r"!\[[^\]]*\]\([^)]*\)|\[([^\]]*)\]\([^)]*\)|[*_`]{1,3}")


def _md_inline(line: str) -> str:
    """Links keep their text; images, emphasis and code marks go."""
    return _MD_MARKUP.sub(lambda m: m.group(1) or "", line)


def _markdown_sections(body: str) -> list[tuple[str, list[str]]]:
    sections: list[tuple[str, list[str]]] = [("", [])]
    fence = False
    for raw in body.split("\n"):
        line = raw.rstrip()
        if line.lstrip().startswith(("```", "~~~")):
            fence = not fence
            continue
        m = None if fence else _MD_HEADING.match(line)
        if m:
            sections.append((_md_inline(m.group(2)).strip(), []))
        else:
            sections[-1][1].append(_md_inline(line))
    return sections


class _Html(HTMLParser):
    """Text by heading. Scripts, styles, navigation and forms are left out."""

    SKIP = frozenset({"script", "style", "nav", "header", "footer", "noscript", "form", "svg"})
    BLOCK = frozenset(
        {"p", "div", "li", "tr", "br", "table", "ul", "ol", "dd", "dt", "pre", "section"}
    )
    HEADINGS = frozenset({"h1", "h2", "h3", "h4"})

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.title = ""
        self.app = ""
        self.sections: list[tuple[str, list[str]]] = [("", [])]
        self._skip = 0
        self._in_title = False
        self._heading: list[str] | None = None
        self._line: list[str] = []

    def _flush(self) -> None:
        text = " ".join("".join(self._line).split())
        if text:
            self.sections[-1][1].append(text)
        self._line = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        if tag in self.SKIP:
            self._skip += 1
        elif tag == "meta":
            a = dict(attrs)
            if (a.get("name") or "").casefold() == "app" and a.get("content"):
                self.app = a["content"] or ""
        elif tag == "title":
            self._in_title = True
        elif tag in self.HEADINGS and not self._skip:
            self._flush()
            self._heading = []
        elif tag in self.BLOCK:
            self._flush()

    def handle_endtag(self, tag: str) -> None:
        if tag in self.SKIP:
            self._skip = max(0, self._skip - 1)
        elif tag == "title":
            self._in_title = False
        elif tag in self.HEADINGS and self._heading is not None:
            heading = " ".join("".join(self._heading).split())
            self._heading = None
            if heading:
                self.sections.append((heading, []))
        elif tag in self.BLOCK:
            self._flush()
            if tag in ("p", "ul", "ol", "table", "pre"):
                self.sections[-1][1].append("")

    def handle_data(self, data: str) -> None:
        if self._in_title:
            self.title += data
        elif self._skip:
            return
        elif self._heading is not None:
            self._heading.append(data)
        else:
            self._line.append(data)

    def close(self) -> None:
        super().close()
        self._flush()


def _paragraphs(lines: list[str]) -> list[str]:
    out: list[str] = []
    cur: list[str] = []
    for line in lines:
        if line.strip():
            cur.append(line.strip())
        elif cur:
            out.append("\n".join(cur))
            cur = []
    if cur:
        out.append("\n".join(cur))
    return out


def _chunks(paragraphs: list[str]) -> list[str]:
    """Paragraphs joined up to the passage size; a longer paragraph is cut at a
    sentence or line end."""
    out: list[str] = []
    cur = ""
    for p in paragraphs:
        while len(p) > MAX_PASSAGE_CHARS:
            cut = max(p.rfind(". ", 0, MAX_PASSAGE_CHARS), p.rfind("\n", 0, MAX_PASSAGE_CHARS))
            cut = cut + 1 if cut > MAX_PASSAGE_CHARS // 3 else MAX_PASSAGE_CHARS
            head, p = p[:cut].strip(), p[cut:].strip()
            if cur:
                out.append(cur)
                cur = ""
            out.append(head)
        if cur and len(cur) + len(p) + 2 > MAX_PASSAGE_CHARS:
            out.append(cur)
            cur = ""
        cur = f"{cur}\n\n{p}" if cur else p
    if cur:
        out.append(cur)
    return out


def _short(text: str, limit: int = MAX_TITLE) -> str:
    text = " ".join(text.split())
    return text if len(text) <= limit else text[: limit - 1] + "…"


def parse_page(text: str, file: str) -> Page:
    """Cut one page's text into passages. ``file`` is its path inside the docs folder."""
    suffix = Path(file).suffix.casefold()
    meta: dict[str, str] = {}
    title = ""
    if suffix in (".html", ".htm"):
        parser = _Html()
        parser.feed(text)
        parser.close()
        sections = parser.sections
        title = parser.title
        meta = {"app": parser.app}
    else:
        meta, body = _header(text.replace("\r\n", "\n"))
        if suffix == ".txt":
            sections = [("", body.split("\n"))]
        else:
            sections = _markdown_sections(body)
        title = meta.get("title", "")
    if not title.strip():
        # The first heading, else the first line, else the file name.
        title = next((h for h, _ in sections if h), "")
    if not title.strip() and suffix == ".txt":
        first = next((line for line in sections[0][1] if line.strip()), "")
        title = first
    if not title.strip():
        title = Path(file).stem.replace("-", " ").replace("_", " ")
    title = _short(title)
    apps = _apps(meta.get("app", "") or meta.get("apps", ""))

    passages: list[Passage] = []
    for heading, lines in sections:
        for chunk in _chunks(_paragraphs(lines)):
            passages.append(
                Passage(
                    id=f"{file}#{len(passages) + 1}",
                    page=title,
                    section=_short(heading),
                    text=chunk,
                    file=file,
                    apps=apps,
                )
            )
    return Page(file=file, title=title, apps=apps, passages=tuple(passages))


def load_page(path: Path, root: Path) -> Page:
    """Read one file under ``root``. Links that lead outside ``root`` are refused."""
    rel = path.relative_to(root).as_posix()
    try:
        real = path.resolve(strict=True)
        if not real.is_relative_to(root.resolve(strict=True)):
            raise PageError(f"{rel}: links outside the docs folder are not read")
        size = real.stat().st_size
    except OSError as exc:
        raise PageError(f"{rel}: cannot be read ({exc.strerror or exc})") from None
    if size > MAX_FILE_BYTES:
        raise PageError(f"{rel}: larger than {MAX_FILE_BYTES // (1024 * 1024)} MB")
    try:
        data = real.read_bytes()
    except OSError as exc:
        raise PageError(f"{rel}: cannot be read ({exc.strerror or exc})") from None
    try:
        text = data.decode("utf-8-sig")
    except UnicodeDecodeError:
        raise PageError(f"{rel}: not UTF-8 text") from None
    page = parse_page(text, rel)
    if not page.passages:
        raise PageError(f"{rel}: no text found")
    return page
