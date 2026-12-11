"""Rectangles in physical pixels. ``right`` and ``bottom`` are exclusive (as in WP2)."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any


@dataclass(frozen=True)
class Rect:
    left: int
    top: int
    right: int
    bottom: int

    @classmethod
    def from_json(cls, obj: Any) -> Rect:
        if not isinstance(obj, dict):
            raise ValueError("rect must be an object")
        vals = [obj.get(k) for k in ("left", "top", "right", "bottom")]
        if not all(isinstance(v, int) and not isinstance(v, bool) for v in vals):
            raise ValueError("rect needs whole-number left, top, right, bottom")
        return cls(*vals)  # type: ignore[arg-type]

    def to_json(self) -> dict[str, int]:
        return {"left": self.left, "top": self.top, "right": self.right, "bottom": self.bottom}

    @property
    def width(self) -> int:
        return max(0, self.right - self.left)

    @property
    def height(self) -> int:
        return max(0, self.bottom - self.top)

    @property
    def area(self) -> int:
        return self.width * self.height

    def is_empty(self) -> bool:
        return self.width == 0 or self.height == 0

    def center(self) -> tuple[float, float]:
        return (self.left + self.width / 2, self.top + self.height / 2)

    def contains_point(self, x: float, y: float) -> bool:
        return self.left <= x < self.right and self.top <= y < self.bottom

    def intersection(self, other: Rect) -> Rect:
        r = Rect(
            max(self.left, other.left),
            max(self.top, other.top),
            min(self.right, other.right),
            min(self.bottom, other.bottom),
        )
        return Rect(0, 0, 0, 0) if r.is_empty() else r

    def union(self, other: Rect) -> Rect:
        if self.is_empty():
            return other
        if other.is_empty():
            return self
        return Rect(
            min(self.left, other.left),
            min(self.top, other.top),
            max(self.right, other.right),
            max(self.bottom, other.bottom),
        )

    def fraction_inside(self, other: Rect) -> float:
        return self.intersection(other).area / self.area if self.area else 0.0

    def offset(self, dx: int, dy: int) -> Rect:
        return Rect(self.left + dx, self.top + dy, self.right + dx, self.bottom + dy)

    def pad(self, px: int) -> Rect:
        return Rect(self.left - px, self.top - px, self.right + px, self.bottom + px)

    def scale(self, factor: int) -> Rect:
        return Rect(
            self.left * factor, self.top * factor, self.right * factor, self.bottom * factor
        )
