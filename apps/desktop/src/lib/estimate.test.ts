import type { FormatOptions, VideoInfo } from "@ytd/shared";
import { describe, expect, it } from "vitest";

import { availableHeights, chooseHeight, estimateSize, pickAudio, pickVideo } from "./estimate";

const MB = 1_000_000;

const info: VideoInfo = {
  id: "x",
  url: "https://www.youtube.com/watch?v=x",
  title: "T",
  channel: null,
  thumbnail: null,
  duration: 60,
  viewCount: null,
  uploadDate: null,
  videoFormats: [
    { height: 2160, fps: 60, codec: "av1", hdr: false, size: 400 * MB },
    { height: 2160, fps: 60, codec: "vp9", hdr: false, size: 500 * MB },
    { height: 1080, fps: 60, codec: "av1", hdr: false, size: 90 * MB },
    { height: 1080, fps: 60, codec: "vp9", hdr: false, size: 110 * MB },
    { height: 1080, fps: 60, codec: "h264", hdr: false, size: 150 * MB },
    { height: 720, fps: 30, codec: "h264", hdr: false, size: 40 * MB },
  ],
  audioTracks: [
    { codec: "aac", channels: 2, size: 5 * MB },
    { codec: "opus", channels: 2, size: 4 * MB },
    { codec: "opus", channels: 6, size: 9 * MB },
  ],
};

const base: FormatOptions = {
  mode: "videoAudio",
  maxHeight: 1080,
  container: "mp4",
  audioFormat: "mp3",
  codec: "auto",
};

describe("chooseHeight", () => {
  it("picks best not above the limit, else the nearest higher", () => {
    expect(chooseHeight([2160, 1080, 720], 1440)).toBe(1080);
    expect(chooseHeight([2160, 1080, 720], null)).toBe(2160);
    expect(chooseHeight([1080, 720], 480)).toBe(720);
    expect(chooseHeight([], 480)).toBeNull();
  });

  it("lists unique heights", () => {
    expect(availableHeights(info)).toEqual([2160, 1080, 720]);
  });
});

describe("pickVideo", () => {
  it("auto prefers H.264 at the chosen height", () => {
    expect(pickVideo(info, base)?.codec).toBe("h264");
  });

  it("auto falls back to the best codec when there is no H.264", () => {
    expect(pickVideo(info, { ...base, maxHeight: 2160 })?.codec).toBe("av1");
  });

  it("compatibility keeps H.264 even at lower resolution", () => {
    const v = pickVideo(info, { ...base, maxHeight: 2160, codec: "compatibility" });
    expect(v?.height).toBe(1080);
    expect(v?.codec).toBe("h264");
  });

  it("quality takes the best compression; webm prefers VP9", () => {
    expect(pickVideo(info, { ...base, codec: "quality" })?.codec).toBe("av1");
    expect(pickVideo(info, { ...base, container: "webm" })?.codec).toBe("vp9");
  });
});

describe("pickAudio / estimateSize", () => {
  it("audio-only prefers stereo", () => {
    expect(pickAudio(info, { ...base, mode: "audioOnly", audioFormat: "opus" })?.channels).toBe(2);
    expect(pickAudio(info, { ...base, mode: "audioOnly" })?.codec).toBe("aac");
  });

  it("sums video and audio", () => {
    expect(estimateSize(info, base)).toBe(155 * MB);
    expect(estimateSize(info, { ...base, mode: "videoOnly" })).toBe(150 * MB);
    expect(estimateSize(info, { ...base, mode: "audioOnly" })).toBe(5 * MB);
  });

  it("is unknown when the video size is unknown", () => {
    const noSize = { ...info, videoFormats: [{ ...info.videoFormats[5]!, size: null }] };
    expect(estimateSize(noSize, base)).toBeNull();
  });
});
