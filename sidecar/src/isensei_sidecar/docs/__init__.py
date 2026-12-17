"""Company docs: a team's own how-to pages, searched locally to answer questions after
recorded lessons and before the models' own knowledge.

- :mod:`.pages`: reading Markdown, text and HTML pages and cutting them into passages.
- :mod:`.search`: local keyword search (BM25) in Arabic and English.
- :mod:`.library`: where pages live, and keeping the index current.
- :mod:`.answer`: the answer from a passage, under the two-model rule.
"""

from isensei_sidecar.docs.answer import Docs
from isensei_sidecar.docs.library import Library
from isensei_sidecar.docs.pages import Page, PageError, Passage, load_page, parse_page

__all__ = ["Docs", "Library", "Page", "PageError", "Passage", "load_page", "parse_page"]
