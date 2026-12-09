import { describe, expect, it } from "vitest";

import { snapQuality } from "./options";

describe("snapQuality", () => {
  it("keeps standard heights and «best»", () => {
    expect(snapQuality(1080)).toBe(1080);
    expect(snapQuality(360)).toBe(360);
    expect(snapQuality(null)).toBeNull();
  });

  it("rounds odd heights up to the nearest option", () => {
    expect(snapQuality(1920)).toBe(2160);
    expect(snapQuality(1350)).toBe(1440);
    expect(snapQuality(240)).toBe(360);
  });

  it("falls back to «best» above every option", () => {
    expect(snapQuality(8640)).toBeNull();
  });
});
