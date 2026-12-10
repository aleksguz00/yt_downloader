// Кэш сведений в памяти: вернулись к той же выдаче или открыли то же видео ещё раз —
// ответ сразу, без нового запуска yt-dlp (каждый — секунды). Превью картинок кэширует
// сам WebView (обычный HTTP-кэш), здесь их нет.

import type { FeedPage, FeedSource, LinkInfo } from "@ytd/shared";

import { api } from "./api";

/** Последние `max` записей, каждая живёт `ttlMs`. Самая давно использованная вытесняется первой. */
export class TtlCache<V> {
  private readonly map = new Map<string, { value: V; expires: number }>();

  constructor(
    private readonly max: number,
    private readonly ttlMs: number,
    private readonly now: () => number = Date.now,
  ) {}

  get(key: string): V | undefined {
    const entry = this.map.get(key);
    if (!entry) return undefined;
    this.map.delete(key);
    if (entry.expires <= this.now()) return undefined;
    // Map помнит порядок вставки: переставляем в конец — «использована только что».
    this.map.set(key, entry);
    return entry.value;
  }

  set(key: string, value: V): void {
    this.map.delete(key);
    this.map.set(key, { value, expires: this.now() + this.ttlMs });
    while (this.map.size > this.max) {
      const oldest = this.map.keys().next().value;
      if (oldest === undefined) break;
      this.map.delete(oldest);
    }
  }

  delete(key: string): void {
    this.map.delete(key);
  }

  clear(): void {
    this.map.clear();
  }

  /** Удалить записи, ключ которых подходит. */
  deleteWhere(test: (key: string) => boolean): void {
    for (const key of [...this.map.keys()]) if (test(key)) this.map.delete(key);
  }
}

/**
 * Запрос через кэш. Хранится сам промис: одинаковые запросы, пришедшие одновременно,
 * ждут один ответ. Ошибки не кэшируются — «Повторить» действительно спросит заново.
 */
export function cached<V>(
  cache: TtlCache<Promise<V>>,
  key: string,
  load: () => Promise<V>,
): Promise<V> {
  const hit = cache.get(key);
  if (hit) return hit;
  const promise = load();
  cache.set(key, promise);
  promise.catch(() => {
    if (cache.get(key) === promise) cache.delete(key);
  });
  return promise;
}

const MINUTE = 60_000;
const probes = new TtlCache<Promise<LinkInfo>>(300, 15 * MINUTE);
const feeds = new TtlCache<Promise<FeedPage>>(100, 10 * MINUTE);

/**
 * Забыть всё: после входа в аккаунт или выхода прежние ответы неверны (закрытые видео
 * стали доступны, «нужен вход» больше не нужен — или наоборот).
 */
export function clearCache(): void {
  probes.clear();
  feeds.clear();
}

/** Что по ссылке (видео или плейлист) — через кэш. */
export function probeCached(url: string): Promise<LinkInfo> {
  const trimmed = url.trim();
  return cached(probes, trimmed, () => api.probeUrl(trimmed));
}

const feedKey = (source: FeedSource, offset: number, count: number) =>
  JSON.stringify([source, offset, count]);

/** Страница выдачи — через кэш. */
export function feedPageCached(
  source: FeedSource,
  offset: number,
  count: number,
): Promise<FeedPage> {
  return cached(feeds, feedKey(source, offset, count), () => api.feedPage(source, offset, count));
}

/** Забыть все страницы ленты: «Обновить» должно спросить YouTube заново. */
export function forgetFeed(source: FeedSource): void {
  // Ключ — `[источник,смещение,количество]`: у страниц одной ленты общее начало.
  const prefix = feedKey(source, 0, 0).replace(/0,0\]$/, "");
  feeds.deleteWhere((key) => key.startsWith(prefix));
}
