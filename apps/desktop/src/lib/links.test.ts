import { describe, expect, it } from "vitest";

import { linkKey, parseLinks, playlistUrlOf } from "./links";

describe("parseLinks", () => {
  it("finds links separated by newlines, spaces, commas and junk", () => {
    const text = `
      1) https://www.youtube.com/watch?v=dQw4w9WgXcQ,
      - youtu.be/jNQXAC9IVRw; see also: https://youtube.com/shorts/aqz-KE-bpKQ.
      just text, no links here
      (www.youtube.com/watch?v=9bZkp7q19f0)
    `;
    expect(parseLinks(text)).toEqual({
      urls: [
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://youtu.be/jNQXAC9IVRw",
        "https://youtube.com/shorts/aqz-KE-bpKQ",
        "https://www.youtube.com/watch?v=9bZkp7q19f0",
      ],
      duplicates: 0,
    });
  });

  it("drops repeats of the same video written differently", () => {
    const text = [
      "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
      "https://youtu.be/dQw4w9WgXcQ?si=abc",
      "https://m.youtube.com/watch?v=dQw4w9WgXcQ&t=42",
      "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
      "https://www.youtube.com/shorts/dQw4w9WgXcQ",
      "https://youtu.be/jNQXAC9IVRw",
    ].join("\n");
    const parsed = parseLinks(text);
    expect(parsed.urls).toEqual([
      "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
      "https://youtu.be/jNQXAC9IVRw",
    ]);
    expect(parsed.duplicates).toBe(4);
  });

  it("keeps non-YouTube links (yt-dlp decides whether it can download them)", () => {
    expect(parseLinks("https://vimeo.com/76979871 http://example.com/a/").urls).toEqual([
      "https://vimeo.com/76979871",
      "http://example.com/a/",
    ]);
  });

  it("splits links glued together when newlines were lost", () => {
    expect(
      parseLinks("https://youtu.be/aaaaaaaaaaahttps://youtu.be/bbbbbbbbbbbhttp://example.com/x")
        .urls,
    ).toEqual([
      "https://youtu.be/aaaaaaaaaaa",
      "https://youtu.be/bbbbbbbbbbb",
      "http://example.com/x",
    ]);
  });

  it("returns nothing for text without links", () => {
    expect(parseLinks("hello, world. youtube").urls).toEqual([]);
    expect(parseLinks("").urls).toEqual([]);
  });
});

describe("linkKey", () => {
  it("uses the video id for YouTube video links", () => {
    expect(linkKey("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL123")).toBe(
      "yt:dQw4w9WgXcQ",
    );
    expect(linkKey("https://www.youtube.com/embed/dQw4w9WgXcQ")).toBe("yt:dQw4w9WgXcQ");
    expect(linkKey("https://www.youtube.com/live/dQw4w9WgXcQ?feature=share")).toBe(
      "yt:dQw4w9WgXcQ",
    );
  });

  it("uses the list id for playlist links", () => {
    expect(linkKey("https://www.youtube.com/playlist?list=PL123")).toBe("list:PL123");
    expect(linkKey("https://youtube.com/playlist?list=PL123")).toBe("list:PL123");
  });

  it("ignores www., trailing slash and fragment for other links", () => {
    expect(linkKey("https://www.example.com/video/#top")).toBe(
      linkKey("https://example.com/video"),
    );
    expect(linkKey("https://example.com/a?x=1")).not.toBe(linkKey("https://example.com/a?x=2"));
  });
});

describe("playlistUrlOf", () => {
  it("turns a video opened from a playlist into the playlist link", () => {
    expect(
      playlistUrlOf("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLabc_123&index=3"),
    ).toBe("https://www.youtube.com/playlist?list=PLabc_123");
    expect(playlistUrlOf("https://youtu.be/dQw4w9WgXcQ?list=PLx")).toBe(
      "https://www.youtube.com/playlist?list=PLx",
    );
  });

  it("ignores links without a list, mixes and personal lists", () => {
    expect(playlistUrlOf("https://www.youtube.com/watch?v=dQw4w9WgXcQ")).toBeNull();
    expect(
      playlistUrlOf("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDdQw4w9WgXcQ"),
    ).toBeNull();
    expect(playlistUrlOf("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=WL")).toBeNull();
    expect(playlistUrlOf("https://example.com/watch?list=PLx")).toBeNull();
    expect(playlistUrlOf("not a url")).toBeNull();
  });
});
