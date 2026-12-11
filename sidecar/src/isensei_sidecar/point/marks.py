"""Draws the numbered boxes ("set of marks") on the window image, and builds the
zoomed-in view used when the two models disagree."""

from __future__ import annotations

from dataclasses import dataclass

from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.image import PALETTE, Bitmap, draw_label, label_size
from isensei_sidecar.point.types import Candidate, Snapshot

ZOOM_MIN_PAD = 80
ZOOM_TARGET_SIDE = 1400
ZOOM_MAX_FACTOR = 3
ZOOM_MIN_INSIDE = 0.6


@dataclass(frozen=True)
class View:
    """What one model call sees: an image (or none) and the boxes drawn on it."""

    png_base64: str | None
    candidates: tuple[Candidate, ...]


def label_scale(img: Bitmap) -> int:
    return max(3, round(max(img.width, img.height) / 600))


def draw_marks(img: Bitmap, boxes: list[tuple[int, Rect]], scale: int | None = None) -> Bitmap:
    """Returns a copy of ``img`` with each (number, rect in image pixels) outlined
    and tagged. Labels sit just above the box, or inside it at the top edge."""
    out = img.copy()
    s = scale or label_scale(out)
    thickness = max(2, s - 1)
    colours = {n: PALETTE[n % len(PALETTE)] for n, _ in boxes}
    for n, r in boxes:
        out.outline(r, colours[n], thickness)
    for n, r in boxes:
        text = str(n)
        w, h = label_size(len(text), s)
        x = min(max(0, r.left), max(0, out.width - w))
        y = r.top - h if r.top - h >= 0 else max(0, r.top)
        y = min(y, max(0, out.height - h))
        draw_label(out, x, y, text, colours[n], s)
    return out


def visible(snapshot: Snapshot, c: Candidate) -> bool:
    """A candidate is usable if its box shows inside the captured image."""
    if c.rect.is_empty():
        return False
    if snapshot.image is None:
        return True
    return snapshot.to_image(c.rect).fraction_inside(snapshot.image.rect) >= 0.5


def full_view(snapshot: Snapshot, candidates: tuple[Candidate, ...]) -> View:
    if snapshot.image is None:
        return View(None, candidates)
    boxes = [(c.id, snapshot.to_image(c.rect)) for c in candidates]
    return View(draw_marks(snapshot.image, boxes).to_png_base64(), candidates)


def zoom_region(snapshot: Snapshot, focus: list[Rect]) -> Rect:
    """Image-pixel region around the boxes in question, with room for context."""
    assert snapshot.image is not None  # noqa: S101 - callers check
    region = Rect(0, 0, 0, 0)
    for r in focus:
        region = region.union(snapshot.to_image(r))
    pad = max(ZOOM_MIN_PAD, int(0.6 * max(region.width, region.height)))
    region = region.pad(pad).intersection(snapshot.image.rect)
    return region


def zoom_view(
    snapshot: Snapshot, candidates: tuple[Candidate, ...], focus: list[Rect]
) -> View | None:
    """The part of the window around ``focus``, enlarged, with only the boxes that
    sit inside it drawn. None when there is no image to zoom into."""
    if snapshot.image is None or not focus:
        return None
    region = zoom_region(snapshot, focus)
    if region.is_empty():
        return None
    inside = tuple(
        c
        for c in candidates
        if snapshot.to_image(c.rect).fraction_inside(region) >= ZOOM_MIN_INSIDE
    )
    if not inside:
        return None
    factor = max(1, min(ZOOM_MAX_FACTOR, ZOOM_TARGET_SIDE // max(region.width, region.height)))
    crop = snapshot.image.crop(region).enlarge(factor)
    boxes = [
        (
            c.id,
            snapshot.to_image(c.rect)
            .intersection(region)
            .offset(-region.left, -region.top)
            .scale(factor),
        )
        for c in inside
    ]
    return View(draw_marks(crop, boxes).to_png_base64(), inside)


def single_mark_view(snapshot: Snapshot, stand_in: Candidate) -> View | None:
    """Zoomed view with one box, numbered as ``stand_in.id``, around its rect. Used to
    double-check a raw-vision point."""
    if snapshot.image is None:
        return None
    region = zoom_region(snapshot, [stand_in.rect])
    if region.is_empty():
        return None
    factor = max(1, min(ZOOM_MAX_FACTOR, ZOOM_TARGET_SIDE // max(region.width, region.height)))
    crop = snapshot.image.crop(region).enlarge(factor)
    box = snapshot.to_image(stand_in.rect).intersection(region).offset(-region.left, -region.top)
    return View(draw_marks(crop, [(stand_in.id, box.scale(factor))]).to_png_base64(), (stand_in,))


def proposal_view(snapshot: Snapshot, proposed: tuple[Candidate, ...]) -> View:
    """The region around the proposed boxes, enlarged when it is small, with only
    those boxes drawn. Falls back to the whole window when there is no image."""
    if snapshot.image is None:
        return View(None, proposed)
    region = zoom_region(snapshot, [c.rect for c in proposed])
    if region.is_empty():
        region = snapshot.image.rect
    factor = max(1, min(ZOOM_MAX_FACTOR, ZOOM_TARGET_SIDE // max(region.width, region.height)))
    crop = snapshot.image.crop(region).enlarge(factor)
    boxes = [
        (
            c.id,
            snapshot.to_image(c.rect)
            .intersection(region)
            .offset(-region.left, -region.top)
            .scale(factor),
        )
        for c in proposed
    ]
    return View(draw_marks(crop, boxes).to_png_base64(), proposed)
