import type { HistoryEntry, HistoryStatus } from "@ytd/shared";
import { describe, expect, it } from "vitest";

import { baseName, canRetry, daysAgo, dirName, filterHistory, historyBlocks } from "./history";

function entry(
  id: number,
  status: HistoryStatus,
  opts: { group?: string; title?: string; path?: string; missing?: boolean; at?: number } = {},
): HistoryEntry {
  return {
    id,
    request: {
      url: `https://youtu.be/v${id}`,
      title: opts.title ?? `Video ${id}`,
      thumbnail: null,
      duration: null,
      options: {
        mode: "videoAudio",
        maxHeight: null,
        container: "mp4",
        audioFormat: "mp3",
        codec: "auto",
      },
      outputDir: null,
      fileName: null,
      group: opts.group ? { id: opts.group, title: `Playlist ${opts.group}` } : null,
    },
    status,
    outputPath: opts.path ?? null,
    size: null,
    error: null,
    skipped: [],
    finishedAt: opts.at ?? 1000 - id,
    fileMissing: opts.missing ?? false,
  };
}

describe("historyBlocks", () => {
  it("gathers playlist videos at the place of the newest one, in download order", () => {
    // Новые сверху: 5 (плейлист a), 4 (одиночное), 3 (a), 2 (b), 1 (a).
    const entries = [
      entry(5, "done", { group: "a" }),
      entry(4, "done"),
      entry(3, "failed", { group: "a" }),
      entry(2, "done", { group: "b" }),
      entry(1, "done", { group: "a" }),
    ];
    const blocks = historyBlocks(entries);
    expect(blocks.map((b) => b.key)).toEqual(["g:a", "e:4", "g:b"]);
    expect(blocks[0]?.entries.map((e) => e.id)).toEqual([1, 3, 5]);
    expect(blocks[0]?.finishedAt).toBe(entries[0]?.finishedAt);
  });
});

describe("filterHistory", () => {
  const entries = [
    entry(1, "done", { title: "Lo-fi Beats", path: "/home/u/Music/beats.mp3" }),
    entry(2, "failed", { title: "Cooking", group: "x" }),
  ];

  it("filters by status", () => {
    expect(filterHistory(entries, "failed", "").map((e) => e.id)).toEqual([2]);
    expect(filterHistory(entries, "all", "")).toHaveLength(2);
  });

  it("searches title, file name and playlist, ignoring case", () => {
    expect(filterHistory(entries, "all", "LO-FI").map((e) => e.id)).toEqual([1]);
    expect(filterHistory(entries, "all", "beats.mp3").map((e) => e.id)).toEqual([1]);
    expect(filterHistory(entries, "all", "playlist x").map((e) => e.id)).toEqual([2]);
    expect(filterHistory(entries, "done", "cooking")).toEqual([]);
  });
});

describe("helpers", () => {
  it("splits Linux and Windows paths", () => {
    expect(baseName("/home/u/a b.mp4")).toBe("a b.mp4");
    expect(baseName("C:\\Users\\u\\Downloads\\v.mkv")).toBe("v.mkv");
    expect(dirName("C:\\Users\\u\\Downloads\\v.mkv")).toBe("C:\\Users\\u\\Downloads");
    expect(dirName("/home/u/v.mkv")).toBe("/home/u");
  });

  it("offers retry for failed and missing files only", () => {
    expect(canRetry(entry(1, "failed"))).toBe(true);
    expect(canRetry(entry(1, "done", { missing: true }))).toBe(true);
    expect(canRetry(entry(1, "done"))).toBe(false);
  });

  it("counts calendar days, not 24-hour periods", () => {
    const now = new Date(2026, 11, 10, 0, 30).getTime();
    const lateYesterday = new Date(2026, 11, 9, 23, 50).getTime() / 1000;
    expect(daysAgo(now / 1000, now)).toBe(0);
    expect(daysAgo(lateYesterday, now)).toBe(1);
    expect(daysAgo(new Date(2026, 11, 1, 12).getTime() / 1000, now)).toBe(9);
  });
});
