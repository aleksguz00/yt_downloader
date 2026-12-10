import { describe, expect, it, vi } from "vitest";

const feedPage = vi.hoisted(() =>
  vi.fn(() => Promise.resolve({ items: [], hasMore: false, channel: null })),
);
vi.mock("./api", () => ({ api: { feedPage } }));

import type { FeedSource } from "@ytd/shared";

import { cached, clearCache, feedPageCached, forgetFeed, TtlCache } from "./cache";

describe("TtlCache", () => {
  it("forgets expired entries", () => {
    let now = 0;
    const cache = new TtlCache<number>(10, 100, () => now);
    cache.set("a", 1);
    now = 99;
    expect(cache.get("a")).toBe(1);
    now = 100;
    expect(cache.get("a")).toBeUndefined();
  });

  it("evicts the least recently used entry", () => {
    const cache = new TtlCache<number>(2, 1000, () => 0);
    cache.set("a", 1);
    cache.set("b", 2);
    cache.get("a"); // «a» использовали — вытеснится «b»
    cache.set("c", 3);
    expect(cache.get("a")).toBe(1);
    expect(cache.get("b")).toBeUndefined();
    expect(cache.get("c")).toBe(3);
  });
});

describe("cached", () => {
  it("shares one request and keeps the answer", async () => {
    const cache = new TtlCache<Promise<string>>(10, 1000);
    const load = vi.fn(() => Promise.resolve("info"));
    const [a, b] = await Promise.all([cached(cache, "k", load), cached(cache, "k", load)]);
    expect([a, b]).toEqual(["info", "info"]);
    await cached(cache, "k", load);
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("does not keep errors", async () => {
    const cache = new TtlCache<Promise<string>>(10, 1000);
    const load = vi
      .fn<() => Promise<string>>()
      .mockRejectedValueOnce(new Error("offline"))
      .mockResolvedValueOnce("info");
    await expect(cached(cache, "k", load)).rejects.toThrow("offline");
    await expect(cached(cache, "k", load)).resolves.toBe("info");
  });
});

describe("feed cache", () => {
  const subs: FeedSource = { kind: "account", feed: "subscriptions" };
  const liked: FeedSource = { kind: "account", feed: "liked" };

  it("refresh forgets only pages of that feed", async () => {
    clearCache();
    feedPage.mockClear();
    await feedPageCached(subs, 0, 20);
    await feedPageCached(subs, 20, 20);
    await feedPageCached(liked, 0, 20);
    await feedPageCached(subs, 0, 20);
    expect(feedPage).toHaveBeenCalledTimes(3);

    forgetFeed(subs);
    await feedPageCached(subs, 0, 20);
    await feedPageCached(subs, 20, 20);
    await feedPageCached(liked, 0, 20);
    expect(feedPage).toHaveBeenCalledTimes(5);

    clearCache();
    await feedPageCached(liked, 0, 20);
    expect(feedPage).toHaveBeenCalledTimes(6);
  });
});
