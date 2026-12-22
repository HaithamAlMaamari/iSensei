// Where the explanation bubble sits next to the pointer.
//
// Screen coordinates never mirror: the pointer tip is always exactly on the
// target. Only the bubble mirrors: for left-to-right text it opens to the
// right of the pointer, for right-to-left text to the left, so the reader's
// eye starts next to the pointer. It flips to the other side, or above, when
// it would run off the monitor. A bubble taller than the room on either side
// is moved up or down to stay on screen, so long explanations never run off
// the bottom edge. `beside` names a control whose every part the person needs to
// see (a grid of squares): the bubble then sits next to all of it.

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
  maxW: 352,
  maxH: 120,
  gap: 12,
};

/** `DEFAULT_BUBBLE` with the bubble's real height, once it is known. */
export function withHeight(height: number | null): BubbleSize {
  return height ? { ...DEFAULT_BUBBLE, maxH: height } : DEFAULT_BUBBLE;
}

export function bubbleLayout(
  at: Point,
  viewport: { width: number; height: number },
  dir: "ltr" | "rtl",
  s: BubbleSize = DEFAULT_BUBBLE,
  beside?: { left: number; right: number },
): BubbleLayout {
  let fromRight = at.x + s.pointerW;
  let fromLeft = at.x - s.gap;
  let fitsRight = fromRight + s.maxW <= viewport.width;
  let fitsLeft = fromLeft - s.maxW >= 0;
  if (beside) {
    // Beside the whole control, if there is room on either side of it.
    const right = Math.max(fromRight, beside.right + s.gap);
    const left = Math.min(fromLeft, beside.left - s.gap);
    const roomRight = right + s.maxW <= viewport.width;
    const roomLeft = left - s.maxW >= 0;
    if (roomRight || roomLeft) {
      [fromRight, fromLeft] = [right, left];
      [fitsRight, fitsLeft] = [roomRight, roomLeft];
    }
  }
  let side: "left" | "right";
  if (dir === "rtl") side = fitsLeft || !fitsRight ? "left" : "right";
  else side = fitsRight || !fitsLeft ? "right" : "left";

  const below = at.y + s.pointerH - 6; // top of a bubble under the tip
  const above = at.y - s.gap; // bottom of a bubble over the tip
  const roomBelow = viewport.height - below;
  let vertical: "below" | "above";
  if (s.maxH <= roomBelow) vertical = "below";
  else if (s.maxH <= above) vertical = "above";
  else vertical = roomBelow >= above ? "below" : "above";
  const top = vertical === "below" ? below : above - s.maxH;
  // Too tall for either side: keep it on screen, top edge first.
  const y = Math.max(0, Math.min(top, viewport.height - s.maxH));

  const x = side === "right" ? fromRight : fromLeft;
  const shift = `${side === "left" ? "-100%" : "0"}, 0`;
  return { x, y, side, vertical, shift };
}
