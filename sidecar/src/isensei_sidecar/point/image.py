"""Small in-memory image helpers in pure Python: no Pillow, no numpy.

The window image arrives from the core as raw BGRA (or as a PNG, for test
fixtures). We draw numbered boxes on it, crop and enlarge it for a zoom re-check,
and encode PNG for the model. Images live in memory only: nothing here writes a
file or logs pixels.
"""

from __future__ import annotations

import base64
import binascii
import struct
import zlib
from dataclasses import dataclass

from isensei_sidecar.point.geometry import Rect

MAX_SIDE = 16_384
_PNG_SIG = b"\x89PNG\r\n\x1a\n"

# 3x5 digit glyphs, one string per row ("#" is ink).
_DIGITS = {
    "0": ("###", "#.#", "#.#", "#.#", "###"),
    "1": (".#.", "##.", ".#.", ".#.", "###"),
    "2": ("###", "..#", "###", "#..", "###"),
    "3": ("###", "..#", "###", "..#", "###"),
    "4": ("#.#", "#.#", "###", "..#", "..#"),
    "5": ("###", "#..", "###", "..#", "###"),
    "6": ("###", "#..", "###", "#.#", "###"),
    "7": ("###", "..#", "..#", "..#", "..#"),
    "8": ("###", "#.#", "###", "#.#", "###"),
    "9": ("###", "#.#", "###", "..#", "###"),
}

# Strong colours that stay readable with white digits on light and dark apps.
PALETTE: tuple[tuple[int, int, int], ...] = (
    (198, 40, 40),
    (21, 101, 192),
    (46, 125, 50),
    (106, 27, 154),
    (230, 81, 0),
    (0, 105, 92),
    (173, 20, 87),
    (55, 71, 79),
)


class ImageError(ValueError):
    pass


@dataclass
class Bitmap:
    """8-bit RGBA, top-down rows."""

    width: int
    height: int
    rgba: bytearray

    def __post_init__(self) -> None:
        if not (0 < self.width <= MAX_SIDE and 0 < self.height <= MAX_SIDE):
            raise ImageError("image size out of range")
        if len(self.rgba) != self.width * self.height * 4:
            raise ImageError("pixel buffer does not match the image size")

    def __repr__(self) -> str:  # never print pixels
        return f"Bitmap({self.width}x{self.height})"

    @property
    def rect(self) -> Rect:
        return Rect(0, 0, self.width, self.height)

    @classmethod
    def from_bgra(cls, width: int, height: int, bgra: bytes) -> Bitmap:
        if len(bgra) != width * height * 4:
            raise ImageError("BGRA buffer does not match width * height * 4")
        rgba = bytearray(bgra)
        rgba[0::4] = bgra[2::4]
        rgba[2::4] = bgra[0::4]
        rgba[3::4] = b"\xff" * (width * height)  # captures are opaque
        return cls(width, height, rgba)

    def copy(self) -> Bitmap:
        return Bitmap(self.width, self.height, bytearray(self.rgba))

    def crop(self, r: Rect) -> Bitmap:
        r = r.intersection(self.rect)
        if r.is_empty():
            raise ImageError("crop is outside the image")
        stride = self.width * 4
        out = bytearray()
        for y in range(r.top, r.bottom):
            start = y * stride + r.left * 4
            out += self.rgba[start : start + r.width * 4]
        return Bitmap(r.width, r.height, out)

    def enlarge(self, factor: int) -> Bitmap:
        """Nearest-neighbour enlargement by a whole factor (keeps edges crisp)."""
        if factor <= 1:
            return self.copy()
        stride = self.width * 4
        out = bytearray()
        for y in range(self.height):
            row = self.rgba[y * stride : (y + 1) * stride]
            wide = bytearray(len(row) * factor)
            for k in range(factor):
                for c in range(4):
                    wide[k * 4 + c :: 4 * factor] = row[c::4]
            out += bytes(wide) * factor
        return Bitmap(self.width * factor, self.height * factor, out)

    def fill(self, r: Rect, rgb: tuple[int, int, int]) -> None:
        r = r.intersection(self.rect)
        if r.is_empty():
            return
        line = bytes((*rgb, 255)) * r.width
        stride = self.width * 4
        for y in range(r.top, r.bottom):
            start = y * stride + r.left * 4
            self.rgba[start : start + r.width * 4] = line

    def outline(self, r: Rect, rgb: tuple[int, int, int], thickness: int = 2) -> None:
        t = max(1, thickness)
        self.fill(Rect(r.left, r.top, r.right, r.top + t), rgb)
        self.fill(Rect(r.left, r.bottom - t, r.right, r.bottom), rgb)
        self.fill(Rect(r.left, r.top, r.left + t, r.bottom), rgb)
        self.fill(Rect(r.right - t, r.top, r.right, r.bottom), rgb)

    def to_png(self, level: int = 6) -> bytes:
        stride = self.width * 4
        raw = bytearray()
        for y in range(self.height):
            raw += b"\x00"
            raw += self.rgba[y * stride : (y + 1) * stride]

        def chunk(kind: bytes, data: bytes) -> bytes:
            return (
                struct.pack(">I", len(data))
                + kind
                + data
                + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
            )

        header = struct.pack(">IIBBBBB", self.width, self.height, 8, 6, 0, 0, 0)
        return (
            _PNG_SIG
            + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(bytes(raw), level))
            + chunk(b"IEND", b"")
        )

    def to_png_base64(self) -> str:
        return base64.b64encode(self.to_png()).decode("ascii")


def label_size(digits: int, scale: int) -> tuple[int, int]:
    """Width and height of a mark label: digits on a coloured tag with padding."""
    pad = scale
    return digits * 4 * scale - scale + 2 * pad, 5 * scale + 2 * pad


def draw_label(
    img: Bitmap, x: int, y: int, text: str, rgb: tuple[int, int, int], scale: int
) -> Rect:
    """Draws white digits on a coloured tag with its top-left corner at (x, y)."""
    w, h = label_size(len(text), scale)
    tag = Rect(x, y, x + w, y + h)
    img.fill(tag, rgb)
    cx = x + scale
    for ch in text:
        glyph = _DIGITS.get(ch)
        if glyph is None:
            raise ImageError("labels are digits only")
        for gy, row in enumerate(glyph):
            for gx, cell in enumerate(row):
                if cell == "#":
                    px, py = cx + gx * scale, y + scale + gy * scale
                    img.fill(Rect(px, py, px + scale, py + scale), (255, 255, 255))
        cx += 4 * scale
    return tag


def decode_png(data: bytes) -> Bitmap:
    """Decodes 8-bit greyscale, RGB or RGBA PNGs (not interlaced). For fixtures."""
    if not data.startswith(_PNG_SIG):
        raise ImageError("not a PNG")
    pos, idat = len(_PNG_SIG), bytearray()
    width = height = colour = 0
    while pos + 8 <= len(data):
        (length,) = struct.unpack(">I", data[pos : pos + 4])
        kind = data[pos + 4 : pos + 8]
        body = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, depth, colour, _c, _f, interlace = struct.unpack(">IIBBBBB", body)
            if depth != 8 or colour not in (0, 2, 4, 6) or interlace:
                raise ImageError("only 8-bit, non-interlaced grey/RGB/RGBA PNGs are supported")
        elif kind == b"IDAT":
            idat += body
        elif kind == b"IEND":
            break
    channels = {0: 1, 2: 3, 4: 2, 6: 4}.get(colour, 0)
    if not width or not height or not channels:
        raise ImageError("PNG has no image header")
    try:
        raw = zlib.decompress(bytes(idat))
    except zlib.error:
        raise ImageError("PNG data is corrupt") from None
    stride = width * channels
    if len(raw) < height * (stride + 1):
        raise ImageError("PNG data is truncated")
    prev = bytearray(stride)
    pixels = bytearray()
    bpp = channels
    for y in range(height):
        ftype = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1 : (y + 1) * (stride + 1)])
        if ftype == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 0xFF
        elif ftype == 2:
            line = bytearray((a + b) & 0xFF for a, b in zip(line, prev, strict=True))
        elif ftype == 3:
            for i in range(stride):
                left = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif ftype == 4:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[i] = (line[i] + pred) & 0xFF
        elif ftype != 0:
            raise ImageError("PNG uses an unknown filter")
        pixels += line
        prev = line
    n = width * height
    if channels == 4:
        rgba = pixels
    else:
        rgba = bytearray(n * 4)
        if channels == 3:
            for c in range(3):
                rgba[c::4] = pixels[c::3]
        else:
            step = channels
            for c in range(3):
                rgba[c::4] = pixels[0::step]
        rgba[3::4] = pixels[1::2] if channels == 2 else b"\xff" * n
    return Bitmap(width, height, rgba)


def from_json(obj: object) -> Bitmap:
    """``{"width", "height", "bgra": base64}`` from the core, or ``{"png": base64}``."""
    if not isinstance(obj, dict):
        raise ImageError("image must be an object")
    try:
        if "bgra" in obj:
            w, h = obj.get("width"), obj.get("height")
            if not isinstance(w, int) or not isinstance(h, int) or w <= 0 or h <= 0:
                raise ImageError("image needs positive 'width' and 'height'")
            if w > MAX_SIDE or h > MAX_SIDE:
                raise ImageError("image size out of range")
            return Bitmap.from_bgra(w, h, base64.b64decode(str(obj["bgra"]), validate=True))
        if "png" in obj:
            return decode_png(base64.b64decode(str(obj["png"]), validate=True))
    except (binascii.Error, ValueError) as exc:
        if isinstance(exc, ImageError):
            raise
        raise ImageError("image data is not valid base64") from None
    raise ImageError("image needs 'bgra' (with width and height) or 'png'")
