// Where the explanation bubble sits next to the pointer.
//
// Screen coordinates never mirror: the pointer tip is always exactly on the
// target. Only the bubble mirrors: for left-to-right text it opens to the
// right of the pointer, for right-to-left text to the left, so the reader's
// eye starts next to the pointer. It flips to the other side, or above, when
// it would run off the monitor.

import type { Point } from "../windows/overlay/flight";

export interface BubbleLayout {
  /** Anchor in CSS px inside the overlay window. */
  x: number;
  y: number;
  /** Physical side of the pointer the bubble is on. */
  side: "left" | "right";
  /** Whether the bubble is below or above the pointer tip. */
  vertical: "below" | "above";
  /** CSS translate that puts the bubble's corner on the anchor. */
  shift: string;
}

export interface BubbleSize {
  /** Pointer drawing size in CSS px. */
  pointerW: number;
  pointerH: number;
  /** Widest the bubble gets, and a rough height, in CSS px. */
  maxW: number;
  maxH: number;
  /** Gap between the bubble and the pointer. */
  gap: number;
}

export const DEFAULT_BUBBLE: BubbleSize = {
  pointerW: 24,
  pointerH: 30,
  maxW: 352,
  maxH: 120,
  gap: 12,
};

export function bubbleLayout(
  at: Point,
  viewport: { width: number; height: number },
  dir: "ltr" | "rtl",
  s: BubbleSize = DEFAULT_BUBBLE,
): BubbleLayout {
  const fitsRight = at.x + s.pointerW + s.maxW <= viewport.width;
  const fitsLeft = at.x - s.gap - s.maxW >= 0;
  let side: "left" | "right";
  if (dir === "rtl") side = fitsLeft || !fitsRight ? "left" : "right";
  else side = fitsRight || !fitsLeft ? "right" : "left";

  const vertical =
    at.y + s.pointerH + s.maxH > viewport.height ? "above" : "below";

  const x = side === "right" ? at.x + s.pointerW : at.x - s.gap;
  const y = vertical === "below" ? at.y + s.pointerH - 6 : at.y - s.gap;
  const shift = `${side === "left" ? "-100%" : "0"}, ${vertical === "above" ? "-100%" : "0"}`;
  return { x, y, side, vertical, shift };
}
