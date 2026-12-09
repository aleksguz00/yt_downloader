import type { PlaylistEntry } from "@ytd/shared";
import { describe, expect, it } from "vitest";

import { moveItem, numberWidth, parseRange, sortEntries, totalDuration } from "./playlist";

function entry(
  index: number,
  title: string,
  duration: number | null,
  approxTimestamp: number | null = null,
): PlaylistEntry {
  return {
    index,
    id: `id${index}`,
    url: `https://www.youtube.com/watch?v=id${index}`,
    title,
    channel: null,
    duration,
    thumbnail: null,
    approxTimestamp,
    problem: null,
  };
}

const entries = [
  entry(1, "Урок 10", 300, 300),
  entry(2, "урок 2", null, 100),
  entry(3, "Урок 1", 60, null),
  entry(4, "Введение", 600, 200),
];

describe("sortEntries", () => {
  it("keeps or reverses the playlist order", () => {
    expect(sortEntries(entries, "original", false, "ru")).toEqual([1, 2, 3, 4]);
    expect(sortEntries(entries, "reverse", false, "ru")).toEqual([4, 3, 2, 1]);
  });

  it("sorts titles naturally, ignoring case", () => {
    expect(sortEntries(entries, "title", false, "ru")).toEqual([4, 3, 2, 1]);
    expect(sortEntries(entries, "title", true, "ru")).toEqual([1, 2, 3, 4]);
  });

  it("puts unknown duration and date last in both directions", () => {
    expect(sortEntries(entries, "duration", false, "ru")).toEqual([3, 1, 4, 2]);
    expect(sortEntries(entries, "duration", true, "ru")).toEqual([4, 1, 3, 2]);
    expect(sortEntries(entries, "date", false, "ru")).toEqual([2, 4, 1, 3]);
    expect(sortEntries(entries, "date", true, "ru")).toEqual([1, 4, 2, 3]);
  });
});

describe("moveItem", () => {
  it("moves an item to a position among the others", () => {
    expect(moveItem([1, 2, 3, 4], 1, 2)).toEqual([2, 3, 1, 4]);
    expect(moveItem([1, 2, 3, 4], 4, 0)).toEqual([4, 1, 2, 3]);
    expect(moveItem([1, 2, 3, 4], 2, 99)).toEqual([1, 3, 4, 2]);
  });
});

describe("parseRange", () => {
  it("understands lists, ranges and open ends", () => {
    expect([...(parseRange("1-3, 5", 10) ?? [])]).toEqual([1, 2, 3, 5]);
    expect([...(parseRange("8-", 10) ?? [])]).toEqual([8, 9, 10]);
    expect([...(parseRange("-2 7", 10) ?? [])]).toEqual([1, 2, 7]);
    expect([...(parseRange("3 – 1; 12", 10) ?? [])]).toEqual([1, 2, 3]);
  });

  it("rejects text it cannot read", () => {
    expect(parseRange("", 10)).toBeNull();
    expect(parseRange("abc", 10)).toBeNull();
    expect(parseRange("1-2-3", 10)).toBeNull();
    expect(parseRange("-", 10)).toBeNull();
  });
});

describe("numbers and totals", () => {
  it("pads numbers to the width of the last one, at least two digits", () => {
    expect(numberWidth(5, true)).toBe(2);
    expect(numberWidth(120, true)).toBe(3);
    expect(numberWidth(120, false)).toBe(0);
  });

  it("sums known durations", () => {
    expect(totalDuration(entries)).toEqual({ seconds: 960, unknown: 1 });
  });
});
