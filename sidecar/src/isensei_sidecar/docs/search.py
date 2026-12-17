"""Local keyword search over passages (BM25), in Arabic and English.

Words are normalized the same way as for lessons (letter forms unified, marks and
tatweel removed, simple endings dropped), plus common Arabic prefixes and suffixes.
Nothing leaves the machine here.
"""

from __future__ import annotations

import math
from collections import Counter
from dataclasses import dataclass, field

from isensei_sidecar.docs.pages import Passage
from isensei_sidecar.lessons.match import tokens

K1 = 1.2
B = 0.75

_AR_PREFIXES = ("وال", "بال", "كال", "فال", "لل", "ال")
_AR_SUFFIXES = ("ات", "ها", "ين", "ون", "ية", "يه")


def _arabic(word: str) -> bool:
    return any("\u0600" <= ch <= "\u06ff" for ch in word)


def stem(word: str) -> str:
    """A light extra step for Arabic: «الصفوف» and «صفوف», «الخلايا» and «خلايا» match."""
    if not _arabic(word):
        return word
    for p in _AR_PREFIXES:
        if word.startswith(p) and len(word) - len(p) >= 2:
            word = word[len(p) :]
            break
    for s in _AR_SUFFIXES:
        if word.endswith(s) and len(word) - len(s) >= 3:
            word = word[: -len(s)]
            break
    return word


def terms(text: str) -> list[str]:
    return [stem(w) for w in tokens(text)]


@dataclass(frozen=True)
class Hit:
    passage: Passage
    score: float
    coverage: float  # share of the query's words found in the passage
    matched: int = 0  # how many of the query's words the passage has


@dataclass
class Index:
    """BM25 over passages. The page title and section count as part of each passage."""

    passages: tuple[Passage, ...] = ()
    _tf: list[Counter[str]] = field(default_factory=list)
    _len: list[int] = field(default_factory=list)
    _df: Counter[str] = field(default_factory=Counter)
    _avg: float = 1.0

    @classmethod
    def build(cls, passages: tuple[Passage, ...]) -> Index:
        idx = cls(passages)
        for p in passages:
            words = terms(f"{p.page}\n{p.section}\n{p.section}\n{p.text}")
            tf = Counter(words)
            idx._tf.append(tf)
            idx._len.append(len(words))
            idx._df.update(tf.keys())
        idx._avg = (sum(idx._len) / len(idx._len)) if idx._len else 1.0
        return idx

    def search(self, query: str, k: int = 4, allowed: frozenset[str] | None = None) -> list[Hit]:
        """The ``k`` best passages with at least one query word, best first.
        ``allowed``: only these passage ids (the app in front)."""
        q = list(dict.fromkeys(terms(query)))
        if not q or not self.passages:
            return []
        n = len(self.passages)
        hits: list[Hit] = []
        for i, p in enumerate(self.passages):
            if allowed is not None and p.id not in allowed:
                continue
            tf = self._tf[i]
            score = 0.0
            found = 0
            for w in q:
                f = tf.get(w, 0)
                if not f:
                    continue
                found += 1
                df = self._df[w]
                idf = math.log(1 + (n - df + 0.5) / (df + 0.5))
                score += idf * f * (K1 + 1) / (f + K1 * (1 - B + B * self._len[i] / self._avg))
            if found:
                hits.append(Hit(p, score, found / len(q), found))
        hits.sort(key=lambda h: (-h.score, h.passage.id))
        return hits[:k]


def merge(*lists: list[Hit], k: int = 4) -> list[Hit]:
    """Several result lists into one: each passage once, at its best rank."""
    best: dict[str, tuple[int, Hit]] = {}
    for hits in lists:
        for rank, h in enumerate(hits):
            pid = h.passage.id
            if (
                pid not in best
                or rank < best[pid][0]
                or (rank == best[pid][0] and h.score > best[pid][1].score)
            ):
                best[pid] = (rank, h)
    ordered = sorted(best.values(), key=lambda x: (x[0], -x[1].score, x[1].passage.id))
    return [h for _, h in ordered[:k]]
