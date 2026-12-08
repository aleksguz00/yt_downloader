import { describe, expect, it } from "vitest";

import { formatBytes, formatRelative } from "./format";

describe("formatBytes", () => {
  it("formats with locale units", () => {
    expect(formatBytes(512, "en")).toBe("512 B");
    expect(formatBytes(41213724, "en")).toBe("39.3 MB");
    expect(formatBytes(41213724, "ru")).toBe("39,3 МБ");
    expect(formatBytes(206090887, "en")).toBe("197 MB");
  });
});

describe("formatRelative", () => {
  const now = 1_800_000_000_000;
  it("formats past times", () => {
    expect(formatRelative(now / 1000 - 10, "en", now)).toBe("now");
    expect(formatRelative(now / 1000 - 300, "en", now)).toBe("5 minutes ago");
    expect(formatRelative(now / 1000 - 7200, "ru", now)).toBe("2 часа назад");
  });
});
