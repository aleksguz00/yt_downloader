import type { Job, JobStatus } from "@ytd/shared";
import { describe, expect, it } from "vitest";

import { summarizeRun } from "./notify";

function job(id: number, status: JobStatus, group?: string): Job {
  return {
    id,
    request: {
      url: `https://youtu.be/${id}`,
      title: `Video ${id}`,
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
      group: group ? { id: group, title: `Playlist ${group}` } : null,
    },
    status,
    progress: {
      downloaded: 0,
      total: null,
      speed: null,
      eta: null,
      postprocessor: null,
      part: null,
      parts: null,
      ratio: null,
    },
    outputPath: null,
    error:
      status === "failed" ? { kind: "network", message: "timed out", suggestUpdate: false } : null,
    skipped: [],
    createdAt: 0,
  };
}

describe("summarizeRun", () => {
  it("names the only finished download", () => {
    expect(summarizeRun([job(1, "done")], new Set([1]))).toEqual({
      kind: "one",
      title: "Video 1",
      failed: null,
    });
    expect(summarizeRun([job(1, "failed")], new Set([1]))).toEqual({
      kind: "one",
      title: "Video 1",
      failed: "network",
    });
  });

  it("counts results of several downloads, ignoring jobs outside the run", () => {
    const jobs = [
      job(1, "done"),
      job(2, "failed"),
      job(3, "skipped"),
      job(4, "done"),
      job(9, "done"),
    ];
    expect(summarizeRun(jobs, new Set([1, 2, 3, 4]))).toEqual({
      kind: "many",
      done: 2,
      failed: 1,
      existing: 1,
      playlist: null,
    });
  });

  it("names the playlist when the whole run is one playlist", () => {
    const jobs = [job(1, "done", "a"), job(2, "done", "a")];
    expect(summarizeRun(jobs, new Set([1, 2]))).toMatchObject({ playlist: "Playlist a" });
    const mixed = [job(1, "done", "a"), job(2, "done")];
    expect(summarizeRun(mixed, new Set([1, 2]))).toMatchObject({ playlist: null });
  });

  it("stays silent when everything was canceled or removed", () => {
    expect(summarizeRun([job(1, "canceled")], new Set([1]))).toBeNull();
    expect(summarizeRun([], new Set([1]))).toBeNull();
  });

  it("canceled jobs do not turn one result into a summary", () => {
    expect(summarizeRun([job(1, "canceled"), job(2, "done")], new Set([1, 2]))).toMatchObject({
      kind: "one",
      title: "Video 2",
    });
  });
});
