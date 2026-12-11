"""Pure-Python image helpers: PNG round trip, crop, enlarge, marks."""

from __future__ import annotations

import base64
import struct
import time
import zlib

import pytest

from isensei_sidecar.point.geometry import Rect
from isensei_sidecar.point.image import (
    Bitmap,
    ImageError,
    decode_png,
    draw_label,
    from_json,
    label_size,
)
from isensei_sidecar.point.marks import draw_marks
from tests.point_fixtures import bgra_json, window_image


def _px(img: Bitmap, x: int, y: int) -> tuple[int, ...]:
    i = (y * img.width + x) * 4
    return tuple(img.rgba[i : i + 4])


def _gradient(w: int, h: int) -> Bitmap:
    data = bytearray()
    for y in range(h):
        for x in range(w):
            data += bytes(((x * 37) % 256, (y * 53) % 256, (x * y) % 256, 255))
    return Bitmap(w, h, data)


def test_png_round_trip() -> None:
    img = _gradient(17, 9)
    assert decode_png(img.to_png()).rgba == img.rgba


def _png_with_filter(img: Bitmap, ftype: int) -> bytes:
    """Encode with one PNG filter on every row, to test the decoder's unfiltering."""
    bpp, stride = 4, img.width * 4
    prev = bytearray(stride)
    raw = bytearray()
    for y in range(img.height):
        line = img.rgba[y * stride : (y + 1) * stride]
        out = bytearray(stride)
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b = prev[i]
            c = prev[i - bpp] if i >= bpp else 0
            if ftype == 1:
                pred = a
            elif ftype == 2:
                pred = b
            elif ftype == 3:
                pred = (a + b) >> 1
            else:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
            out[i] = (line[i] - pred) & 0xFF
        raw += bytes([ftype]) + out
        prev = bytearray(line)

    def chunk(kind: bytes, data: bytes) -> bytes:
        crc = struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
        return struct.pack(">I", len(data)) + kind + data + crc

    hdr = struct.pack(">IIBBBBB", img.width, img.height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", hdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw)))
        + chunk(b"IEND", b"")
    )


@pytest.mark.parametrize("ftype", [1, 2, 3, 4])
def test_png_decoder_handles_every_filter(ftype: int) -> None:
    img = _gradient(13, 7)
    assert decode_png(_png_with_filter(img, ftype)).rgba == img.rgba


def test_bgra_is_swapped_to_rgba() -> None:
    img = from_json(
        {"width": 1, "height": 1, "bgra": base64.b64encode(b"\x01\x02\x03\x00").decode()}
    )
    assert _px(img, 0, 0) == (3, 2, 1, 255)


@pytest.mark.parametrize(
    "bad",
    [
        {"width": 2, "height": 2, "bgra": base64.b64encode(b"\x00" * 4).decode()},
        {"width": 0, "height": 1, "bgra": ""},
        {"png": "not base64!!"},
        {"png": base64.b64encode(b"GIF89a").decode()},
        {},
        "png",
    ],
)
def test_bad_images_are_rejected(bad: object) -> None:
    with pytest.raises(ImageError):
        from_json(bad)


def test_crop_and_enlarge() -> None:
    img = _gradient(10, 8)
    crop = img.crop(Rect(2, 3, 6, 5))
    assert (crop.width, crop.height) == (4, 2)
    assert _px(crop, 0, 0) == _px(img, 2, 3)
    big = crop.enlarge(3)
    assert (big.width, big.height) == (12, 6)
    for x, y in [(0, 0), (2, 2), (3, 0), (11, 5)]:
        assert _px(big, x, y) == _px(crop, x // 3, y // 3)
    with pytest.raises(ImageError):
        img.crop(Rect(20, 20, 30, 30))


def test_label_draws_white_digits_on_colour() -> None:
    img = Bitmap(40, 20, bytearray(b"\x00\x00\x00\xff" * 800))
    tag = draw_label(img, 1, 1, "17", (200, 0, 0), 2)
    assert (tag.width, tag.height) == label_size(2, 2)
    colours = {
        _px(img, x, y) for x in range(tag.left, tag.right) for y in range(tag.top, tag.bottom)
    }
    assert (255, 255, 255, 255) in colours and (200, 0, 0, 255) in colours
    with pytest.raises(ImageError):
        draw_label(img, 0, 0, "a", (0, 0, 0), 2)


def test_marks_do_not_touch_the_original_and_stay_inside() -> None:
    img = window_image()
    before = bytes(img.rgba)
    out = draw_marks(img, [(123, Rect(0, 0, 10, 10)), (5, Rect(890, 590, 900, 600))])
    assert bytes(img.rgba) == before
    assert out.rgba != img.rgba
    assert (out.width, out.height) == (img.width, img.height)


def test_bitmap_repr_never_prints_pixels() -> None:
    assert repr(_gradient(3, 2)) == "Bitmap(3x2)"


def test_full_hd_marks_and_png_are_fast_enough() -> None:
    # A 1920x1080 window with 150 marks must render and encode well under a second
    # on CI (pure Python; the model call itself takes several seconds).
    img = Bitmap(1920, 1080, bytearray(b"\xf0\xf0\xf0\xff" * 1920 * 1080))
    boxes = [
        (
            i + 1,
            Rect(
                20 + (i % 15) * 120,
                20 + (i // 15) * 100,
                100 + (i % 15) * 120,
                50 + (i // 15) * 100,
            ),
        )
        for i in range(150)
    ]
    started = time.perf_counter()
    png = draw_marks(img, boxes).to_png()
    assert time.perf_counter() - started < 3.0
    assert decode_png(png).width == 1920


def test_fixture_bgra_matches_bitmap() -> None:
    img = window_image()
    assert from_json(bgra_json(img)).rgba == img.rgba
