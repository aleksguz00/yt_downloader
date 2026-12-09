// Выдача поиска и вкладки канала (этап 6): страницы, склеенные в одну ленту карточек.

import type { ChannelHeader, FeedItem, FeedPage, FeedSource } from "@ytd/shared";

/** Сколько карточек за раз: YouTube отдаёт выдачу порциями примерно по 20. */
export const PAGE_SIZE = 20;

export interface Feed {
  source: FeedSource;
  items: FeedItem[];
  /** Сколько элементов выдачи уже запрошено — с этого места следующая страница. */
  offset: number;
  /** Первая страница. `error` — как пришло из Rust; переводится при показе. */
  status: "loading" | "ready" | "error";
  /** Следующая страница (SRCH-2). */
  more: "idle" | "loading" | "error";
  error: unknown;
  hasMore: boolean;
  /** Шапка канала — у его вкладок. */
  channel: ChannelHeader | null;
}

export function newFeed(source: FeedSource): Feed {
  return {
    source,
    items: [],
    offset: 0,
    status: "loading",
    more: "idle",
    error: null,
    hasMore: false,
    channel: null,
  };
}

/** Ключ карточки: видео и плейлист с одинаковым id — разные карточки. */
export function itemKey(item: FeedItem): string {
  return `${item.kind}:${item.id}`;
}

/**
 * Пришла страница. Следующая страница — новый запрос с начала выдачи, а выдача YouTube
 * между запросами может чуть сдвинуться: уже показанные карточки не повторяются.
 */
export function withPage(feed: Feed, page: FeedPage, requested: number): Feed {
  const seen = new Set(feed.items.map(itemKey));
  const fresh = page.items.filter((item) => {
    const key = itemKey(item);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
  return {
    ...feed,
    items: [...feed.items, ...fresh],
    offset: feed.offset + requested,
    status: "ready",
    more: "idle",
    error: null,
    hasMore: page.hasMore,
    channel: page.channel ?? feed.channel,
  };
}

/** Ошибка: у первой страницы — вместо выдачи, у следующих — под уже показанными карточками. */
export function withError(feed: Feed, error: unknown): Feed {
  return feed.status === "loading"
    ? { ...feed, status: "error", error }
    : { ...feed, more: "error", error };
}

export function loadingMore(feed: Feed): Feed {
  return { ...feed, more: "loading", error: null };
}
