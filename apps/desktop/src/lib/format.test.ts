import { describe, expect, it } from "vitest";

import {
  formatAgo,
  formatBytes,
  formatCount,
  formatDate,
  formatDuration,
  formatRelative,
} from "./format";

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

describe("formatDuration", () => {
  it("uses m:ss and h:mm:ss", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(65)).toBe("1:05");
    expect(formatDuration(18.6)).toBe("0:19");
    expect(formatDuration(3725)).toBe("1:02:05");
  });
});

describe("formatCount / formatDate", () => {
  it("formats compactly and by locale", () => {
    expect(formatCount(1_234_567, "en")).toBe("1.2M");
    expect(formatCount(950, "ru")).toBe("950");
    expect(formatDate("2014-04-23", "en")).toBe("Apr 23, 2014");
    expect(formatDate("bad", "en")).toBe("bad");
  });
});

describe("formatAgo", () => {
  const now = 1_800_000_000_000;
  const day = 86400;
  const ago = (seconds: number, lang = "en") => formatAgo(now / 1000 - seconds, lang, now);
  it("uses the largest unit, like YouTube", () => {
    expect(ago(30)).toBe("now");
    expect(ago(3 * 3600)).toBe("3 hours ago");
    expect(ago(2 * day)).toBe("2 days ago");
    expect(ago(14 * day)).toBe("2 weeks ago");
    expect(ago(65 * day)).toBe("2 months ago");
    expect(ago(3 * 365 * day, "ru")).toBe("3 года назад");
  });
  it("rounds approximate dates instead of cutting them", () => {
    // «5 лет назад», пересчитанное в дату с точностью до дня, — чуть меньше пяти лет.
    expect(ago(5 * 365.25 * day - 2 * day)).toBe("5 years ago");
    expect(ago(1)).toBe("now");
  });
});
