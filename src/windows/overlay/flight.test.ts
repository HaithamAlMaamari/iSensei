import { describe, expect, it } from "vitest";
import {
  bezier,
  controlPoint,
  easeInOutCubic,
  frameAt,
  legPosition,
  toLocal,
  type FlightLeg,
  type Monitor,
} from "./flight";

const primary: Monitor = {
  index: 0,
  name: "4K",
  x: 0,
  y: 0,
  width: 3840,
  height: 2160,
  scale: 1.5,
  primary: true,
};
const left: Monitor = {
  index: 1,
  name: "1080p",
  x: -1920,
  y: 0,
  width: 1920,
  height: 1080,
  scale: 1,
  primary: false,
};

function leg(partial: Partial<FlightLeg>): FlightLeg {
  return {
    monitor: 0,
    from: { x: 100, y: 900 },
    to: { x: 2000, y: 300 },
    delayMs: 0,
    durationMs: 600,
    isFinal: true,
    ...partial,
  };
}

describe("toLocal", () => {
  it("divides by the monitor scale", () => {
    expect(toLocal({ x: 1500, y: 300 }, primary)).toEqual({ x: 1000, y: 200 });
  });

  it("handles monitors at negative coordinates", () => {
    expect(toLocal({ x: -1, y: 1079 }, left)).toEqual({ x: 1919, y: 1079 });
  });

  it("round-trips back to the same physical pixel within 2 px at fractional scales", () => {
    for (const scale of [1, 1.25, 1.5, 1.75, 2, 2.25, 3]) {
      const m = { ...primary, scale, x: 1920, y: -200 };
      for (const p of [
        { x: 1920, y: -200 },
        { x: 2777, y: 431 },
        { x: 5759, y: 1959 },
      ]) {
        const l = toLocal(p, m);
        expect(Math.abs(l.x * scale + m.x - p.x)).toBeLessThan(2);
        expect(Math.abs(l.y * scale + m.y - p.y)).toBeLessThan(2);
      }
    }
  });
});

describe("easeInOutCubic", () => {
  it("starts at 0, ends at 1, passes 0.5 at the middle", () => {
    expect(easeInOutCubic(0)).toBe(0);
    expect(easeInOutCubic(1)).toBe(1);
    expect(easeInOutCubic(0.5)).toBeCloseTo(0.5, 10);
  });

  it("is monotonic and clamps out-of-range input", () => {
    let prev = -1;
    for (let i = 0; i <= 100; i++) {
      const v = easeInOutCubic(i / 100);
      expect(v).toBeGreaterThanOrEqual(prev);
      prev = v;
    }
    expect(easeInOutCubic(-3)).toBe(0);
    expect(easeInOutCubic(7)).toBe(1);
    expect(easeInOutCubic(Number.NaN)).toBe(0);
  });
});

describe("controlPoint", () => {
  it("bends upward on screen whichever way the pointer flies", () => {
    const a = { x: 0, y: 500 };
    const b = { x: 1000, y: 500 };
    expect(controlPoint(a, b).y).toBeLessThan(500);
    expect(controlPoint(b, a).y).toBeLessThan(500);
  });

  it("caps the bend on long flights and does nothing on tiny ones", () => {
    const c = controlPoint({ x: 0, y: 0 }, { x: 5000, y: 0 });
    expect(c).toEqual({ x: 2500, y: -160 });
    expect(controlPoint({ x: 3, y: 3 }, { x: 3.5, y: 3 })).toEqual({
      x: 3.25,
      y: 3,
    });
  });
});

describe("bezier and legPosition", () => {
  it("starts at from and ends exactly at to", () => {
    const l = leg({});
    const c = controlPoint(l.from, l.to);
    expect(bezier(l.from, c, l.to, 0)).toEqual(l.from);
    expect(bezier(l.from, c, l.to, 1)).toEqual(l.to);
    expect(legPosition(l, 0)).toEqual(l.from);
    expect(legPosition(l, l.durationMs)).toEqual(l.to);
    expect(legPosition(l, l.durationMs + 500)).toEqual(l.to);
  });

  it("moves smoothly: no frame jumps more than 1/8 of the distance at 60 fps", () => {
    const l = leg({});
    const dist = Math.hypot(l.to.x - l.from.x, l.to.y - l.from.y);
    let prev = legPosition(l, 0);
    for (let t = 1000 / 60; t <= l.durationMs + 20; t += 1000 / 60) {
      const p = legPosition(l, t);
      expect(Math.hypot(p.x - prev.x, p.y - prev.y)).toBeLessThan(dist / 8);
      prev = p;
    }
    expect(prev).toEqual(l.to);
  });

  it("treats a zero-length duration as already landed", () => {
    expect(legPosition(leg({ durationMs: 0 }), 0)).toEqual(leg({}).to);
  });
});

describe("frameAt", () => {
  it("hides when this monitor has no legs", () => {
    expect(frameAt([], 0)).toEqual({ kind: "hidden", done: true });
  });

  it("flies, then lands and stays on the final leg", () => {
    const legs = [leg({})];
    expect(frameAt(legs, 100).kind).toBe("flying");
    expect(frameAt(legs, 600)).toEqual({ kind: "landed", at: legs[0].to });
    expect(frameAt(legs, 60_000)).toEqual({ kind: "landed", at: legs[0].to });
  });

  it("on the first monitor of a two-monitor flight: flies to the edge, then hides", () => {
    const legs = [
      leg({ to: { x: 0, y: 300 }, isFinal: false, durationMs: 400 }),
    ];
    expect(frameAt(legs, 200).kind).toBe("flying");
    expect(frameAt(legs, 400)).toEqual({ kind: "hidden", done: true });
  });

  it("on the second monitor: hidden until its leg starts", () => {
    const legs = [leg({ monitor: 1, delayMs: 400, durationMs: 500 })];
    expect(frameAt(legs, 0)).toEqual({ kind: "hidden", done: false });
    expect(frameAt(legs, 399)).toEqual({ kind: "hidden", done: false });
    expect(frameAt(legs, 400)).toEqual({ kind: "flying", at: legs[0].from });
    expect(frameAt(legs, 900)).toEqual({ kind: "landed", at: legs[0].to });
  });
});
