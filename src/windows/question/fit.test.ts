import { describe, expect, it } from "vitest";
import { neededHeight } from "./fit";

describe("neededHeight", () => {
  it("grows by the answer text that is cut off", () => {
    // Not sure + missing key at the starting size: 61 px hidden, no room left.
    expect(neededHeight({ viewport: 220, free: 0, hidden: 61 })).toBe(281);
  });

  it("shrinks back when the content is shorter", () => {
    expect(neededHeight({ viewport: 300, free: 170, hidden: 0 })).toBe(130);
  });

  it("stays put when the content fits exactly", () => {
    expect(neededHeight({ viewport: 220, free: 0, hidden: 0 })).toBe(220);
  });

  it("rounds up, so the last pixel row is not cut", () => {
    expect(neededHeight({ viewport: 220, free: 0.4, hidden: 12.2 })).toBe(232);
  });

  it("grows when rows run past the bottom", () => {
    expect(neededHeight({ viewport: 220, free: -11, hidden: 0 })).toBe(231);
  });

  it("ignores a negative scroll reading", () => {
    expect(neededHeight({ viewport: 220, free: 0, hidden: -1 })).toBe(220);
  });
});
