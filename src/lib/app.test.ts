import { describe, expect, it } from "vitest";
import { APP_NAME, directionOf } from "./app";

describe("app constants", () => {
  it("names the product", () => {
    expect(APP_NAME).toBe("iSensei");
  });

  it("knows Arabic is right-to-left", () => {
    expect(directionOf("ar")).toBe("rtl");
    expect(directionOf("en")).toBe("ltr");
  });
});
