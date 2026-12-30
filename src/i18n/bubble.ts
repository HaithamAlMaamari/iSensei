// Where the explanation bubble sits next to the pointer.
//
// Screen coordinates never mirror: the pointer tip is always exactly on the
// target. Only the bubble mirrors: for left-to-right text it opens to the
// right of the pointer, for right-to-left text to the left, so the reader's
// eye starts next to the pointer. It flips to the other side, or above, when
// it would run off the monitor. A bubble taller than the room on either side
// is moved up or down to stay on screen, so long explanations never run off
// the bottom edge. `clear` is something the person needs to see all of (a grid of
// squares, an open menu, a window that opened): the bubble then sits next to it, or
// covers as little of it as it can.

import type { Point } from "../windows/overlay/flight";

export interface BubbleLayout {
  /** Anchor in CSS px inside the overlay window: `x` is the pointer-side edge,
   * `y` the bubble's top. */
  x: number;
  y: number;
  /** Physical side of the pointer the bubble is on. */
  side: "left" | "right";
  /** Whether the bubble is below or above the pointer tip. */
  vertical: "below" | "above";
  /** CSS translate that puts the bubble's pointer-side edge on the anchor. */
  shift: string;
}

export interface BubbleSize {
  /** Pointer drawing size in CSS px. */
  pointerW: number;
  pointerH: number;
  /** Widest the bubble gets, and its height (measured once drawn), in CSS px. */
  maxW: number;
  maxH: number;
  /** Gap between the bubble and the pointer. */
  gap: number;
}

export const DEFAULT_BUBBLE: BubbleSize = {
  pointerW: 24,
  pointerH: 30,
  maxW: 382, // 22rem of text, with the padding and the edge in bubble.css
  maxH: 120,
  gap: 12,
};

/** A box in CSS px inside the overlay window. */
export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** `DEFAULT_BUBBLE` with the bubble's real height, once it is known. */
export function withHeight(height: number | null): BubbleSize {
  return height ? { ...DEFAULT_BUBBLE, maxH: height } : DEFAULT_BUBBLE;
}

export function bubbleLayout(
  at: Point,
  viewport: { width: number; height: number },
  dir: "ltr" | "rtl",
  s: BubbleSize = DEFAULT_BUBBLE,
  clear?: Box,
): BubbleLayout {
  const near = beside(at, viewport, dir, s);
  if (!clear) return near;
  const wide: Box = {
    left: clear.left - s.gap,
    top: clear.top - s.gap,
    right: clear.right + s.gap,
    bottom: clear.bottom + s.gap,
  };
  if (overlap(boxOf(near, s), wide) === 0) return near;
  return around(at, viewport, dir, s, wide, near);
}

/** Next to the pointer. */
function beside(
  at: Point,
  viewport: { width: number; height: number },
  dir: "ltr" | "rtl",
  s: BubbleSize,
): BubbleLayout {
  const fromRight = at.x + s.pointerW;
  const fromLeft = at.x - s.gap;
  const fitsRight = fromRight + s.maxW <= viewport.width;
  const fitsLeft = fromLeft - s.maxW >= 0;
  let side: "left" | "right";
  if (dir === "rtl") side = fitsLeft || !fitsRight ? "left" : "right";
  else side = fitsRight || !fitsLeft ? "right" : "left";

  // No room at its widest on either side: move it in from the edge, and up or down past
  // the pointer and its ring, which it would otherwise cover.
  const tight = !fitsRight && !fitsLeft;
  const below = at.y + s.pointerH + (tight ? 2 : -6); // top of a bubble under the tip
  const above = at.y - s.gap - (tight ? 8 : 0); // bottom of a bubble over the tip
  const roomBelow = viewport.height - below;
  let vertical: "below" | "above";
  if (s.maxH <= roomBelow) vertical = "below";
  else if (s.maxH <= above) vertical = "above";
  else vertical = roomBelow >= above ? "below" : "above";
  const top = vertical === "below" ? below : above - s.maxH;
  // Too tall for either side: keep it on screen, top edge first.
  const y = Math.max(0, Math.min(top, viewport.height - s.maxH));

  let x = side === "right" ? fromRight : fromLeft;
  if (tight) {
    x =
      side === "right"
        ? Math.max(0, viewport.width - s.maxW)
        : Math.min(viewport.width, s.maxW);
  }
  const shift = `${side === "left" ? "-100%" : "0"}, 0`;
  return { x, y, side, vertical, shift };
}

/** Farthest from the pointer the bubble goes to cover nothing, in CSS px. */
const FARTHEST = 450;

/** Where the bubble is drawn, at its widest. */
export function boxOf(b: BubbleLayout, s: BubbleSize): Box {
  const left = b.side === "right" ? b.x : b.x - s.maxW;
  return { left, top: b.y, right: left + s.maxW, bottom: b.y + s.maxH };
}

function overlap(a: Box, b: Box): number {
  const w = Math.min(a.right, b.right) - Math.max(a.left, b.left);
  const h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
  return Math.max(0, w) * Math.max(0, h);
}

function distance(at: Point, b: Box): number {
  const dx = Math.max(b.left - at.x, at.x - b.right, 0);
  const dy = Math.max(b.top - at.y, at.y - b.bottom, 0);
  return Math.hypot(dx, dy);
}

/**
 * The place on screen that covers the least of `clear`. Of those as good the nearest,
 * where level with the pointer and on the reading side count as nearer. Never over the
 * pointer.
 */
function around(
  at: Point,
  viewport: { width: number; height: number },
  dir: "ltr" | "rtl",
  s: BubbleSize,
  clear: Box,
  near: BubbleLayout,
): BubbleLayout {
  const pointer: Box = {
    left: at.x - s.gap,
    top: at.y - s.gap,
    right: at.x + s.pointerW,
    bottom: at.y + s.pointerH - 6,
  };
  const lefts = [
    Math.max(clear.right, at.x + s.pointerW),
    Math.min(clear.left, at.x - s.gap) - s.maxW,
    boxOf(near, s).left,
    Math.min(at.x + s.pointerW, viewport.width - s.maxW),
    Math.max(at.x - s.gap - s.maxW, 0),
  ];
  const tops = [near.y, clear.top - s.maxH, clear.bottom];
  let best = near;
  let cost = costOf(boxOf(near, s));
  /** Pixels of `clear` it covers, then how far it is, in pixels too. */
  function costOf(b: Box): [number, number] {
    const reading = dir === "rtl" ? b.right <= at.x : b.left >= at.x;
    const level = b.top === near.y;
    const far = distance(at, b) + (reading ? 0 : 250) + (level ? 0 : 150);
    return [overlap(b, clear), far];
  }
  for (const top of tops) {
    for (const left of lefts) {
      const b = { left, top, right: left + s.maxW, bottom: top + s.maxH };
      const onScreen =
        b.left >= 0 &&
        b.top >= 0 &&
        b.right <= viewport.width &&
        b.bottom <= viewport.height;
      if (!onScreen || overlap(b, pointer) > 0) continue;
      if (distance(at, b) > FARTHEST) continue;
      const c = costOf(b);
      if (c[0] > cost[0] || (c[0] === cost[0] && c[1] >= cost[1])) continue;
      cost = c;
      const side = left + s.maxW / 2 >= at.x ? "right" : "left";
      best = {
        x: side === "right" ? left : b.right,
        y: top,
        side,
        vertical: top >= at.y ? "below" : "above",
        shift: `${side === "left" ? "-100%" : "0"}, 0`,
      };
    }
  }
  return best;
}
