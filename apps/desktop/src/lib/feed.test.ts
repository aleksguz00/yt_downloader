import type { FeedItem, FeedPage } from "@ytd/shared";
import { describe, expect, it } from "vitest";

import { loadingMore, newFeed, PAGE_SIZE, withError, withPage } from "./feed";

const video = (id: string): FeedItem => ({
  kind: "video",
  id,
  url: `https://www.youtube.com/watch?v=${id}`,
  title: id,
  channel: null,
  channelUrl: null,
  duration: null,
  thumbnail: null,
  viewCount: null,
  approxTimestamp: null,
  problem: null,
});

const page = (ids: string[], hasMore = true): FeedPage => ({
  items: ids.map(video),
  hasMore,
  channel: null,
});

const source = {
  kind: "search",
  query: { text: "q", kind: "video", order: "relevance", period: "any" },
} as const;

describe("feed pages", () => {
  it("appends pages without repeating cards", () => {
    let feed = withPage(newFeed(source), page(["a", "b"]), PAGE_SIZE);
    expect(feed.status).toBe("ready");
    expect(feed.offset).toBe(PAGE_SIZE);
    // Выдача YouTube между запросами сдвинулась: «b» пришло снова.
    feed = withPage(loadingMore(feed), page(["b", "c"], false), PAGE_SIZE);
    expect(feed.items.map((i) => i.id)).toEqual(["a", "b", "c"]);
    expect(feed.offset).toBe(2 * PAGE_SIZE);
    expect(feed.hasMore).toBe(false);
    expect(feed.more).toBe("idle");
  });

  it("keeps cards when the next page fails", () => {
    const first = withError(newFeed(source), new Error("offline"));
    expect(first.status).toBe("error");

    const shown = withPage(newFeed(source), page(["a"]), PAGE_SIZE);
    const failed = withError(loadingMore(shown), new Error("offline"));
    expect(failed.status).toBe("ready");
    expect(failed.more).toBe("error");
    expect(failed.items).toHaveLength(1);
  });
});
