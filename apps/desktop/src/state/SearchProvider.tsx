import type { ChannelTab, FormatOptions, PlaylistInfo, SearchQuery, VideoInfo } from "@ytd/shared";
import { type ReactNode, useRef, useState } from "react";

import { feedPageCached, probeCached } from "../lib/cache";
import { type Feed, loadingMore, newFeed, PAGE_SIZE, withError, withPage } from "../lib/feed";
import { videoOptions } from "../lib/options";
import {
  type ChannelRef,
  type PlaylistRef,
  SearchContext,
  type SearchView,
  type VideoRef,
} from "./search-context";
import { useSettings } from "./settings-context";
import { usePlaylistState } from "./usePlaylistState";

const EMPTY_QUERY: SearchQuery = { text: "", kind: "video", order: "relevance", period: "any" };

/** Чью ленту обновляет пришедшая страница. */
type FeedTarget =
  { kind: "results"; token: number } | { kind: "tab"; viewId: number; tab: ChannelTab };

/**
 * Поиск (этап 6). Живёт выше роутера: выдача, открытый канал и выбранное в плейлисте
 * не теряются при смене вкладки, а начатая загрузка продолжается.
 */
export function SearchProvider({ children }: { children: ReactNode }) {
  const { settings } = useSettings();
  const playlist = usePlaylistState();
  const [query, setQuery] = useState<SearchQuery>(EMPTY_QUERY);
  const [results, setResults] = useState<Feed | null>(null);
  // Источник правды для экранов — ref: ответы приходят асинхронно и должны видеть
  // актуальный стек (закрытый экран просто игнорирует свой ответ). State — для перерисовки.
  const viewsRef = useRef<SearchView[]>([]);
  const [views, setViews] = useState<SearchView[]>([]);
  const nextId = useRef(1);
  // Ответ на старый поиск не должен перетереть выдачу нового.
  const searchToken = useRef(0);

  const commit = (next: SearchView[]) => {
    viewsRef.current = next;
    setViews(next);
  };
  const updateView = (id: number, fn: (v: SearchView) => SearchView) =>
    commit(viewsRef.current.map((v) => (v.id === id ? fn(v) : v)));
  const push = (view: SearchView) => commit([...viewsRef.current, view]);
  const isOpen = (id: number) => viewsRef.current.some((v) => v.id === id);

  const updateFeed = (target: FeedTarget, fn: (f: Feed) => Feed) => {
    if (target.kind === "results") {
      if (target.token === searchToken.current) setResults((f) => (f ? fn(f) : f));
      return;
    }
    updateView(target.viewId, (v) => {
      const feed = v.kind === "channel" ? v.feeds[target.tab] : undefined;
      return v.kind === "channel" && feed
        ? { ...v, feeds: { ...v.feeds, [target.tab]: fn(feed) } }
        : v;
    });
  };

  /** Запрашивает страницу ленты с места `feed.offset`. */
  const fetchPage = (target: FeedTarget, feed: Feed) => {
    const offset = feed.offset;
    feedPageCached(feed.source, offset, PAGE_SIZE).then(
      // Страница для этого места уже пришла (повторный ответ) — не добавляем дважды.
      (page) => updateFeed(target, (f) => (f.offset === offset ? withPage(f, page, PAGE_SIZE) : f)),
      (error: unknown) => updateFeed(target, (f) => withError(f, error)),
    );
  };

  const closeAll = () => {
    playlist.close();
    commit([]);
  };

  const search = (q: SearchQuery) => {
    const text = q.text.trim();
    const next = { ...q, text };
    setQuery(next);
    if (!text) return;
    closeAll();
    const token = ++searchToken.current;
    const feed = newFeed({ kind: "search", query: next });
    setResults(feed);
    fetchPage({ kind: "results", token }, feed);
  };

  const canLoadMore = (f: Feed | undefined): f is Feed =>
    f !== undefined && f.status === "ready" && f.hasMore && f.more !== "loading";

  const loadMore = (viewId: number | null) => {
    if (viewId === null) {
      if (!canLoadMore(results ?? undefined)) return;
      const feed = loadingMore(results as Feed);
      setResults(feed);
      fetchPage({ kind: "results", token: searchToken.current }, feed);
      return;
    }
    const view = viewsRef.current.find((v) => v.id === viewId);
    if (view?.kind !== "channel") return;
    const current = view.feeds[view.tab];
    if (!canLoadMore(current)) return;
    const feed = loadingMore(current);
    updateView(viewId, () => ({ ...view, feeds: { ...view.feeds, [view.tab]: feed } }));
    fetchPage({ kind: "tab", viewId, tab: view.tab }, feed);
  };

  /** Первая страница вкладки канала (заново — после ошибки). */
  const loadTab = (view: Extract<SearchView, { kind: "channel" }>, tab: ChannelTab) => {
    const feed = newFeed({ kind: "channel", url: view.url, tab });
    updateView(view.id, () => ({ ...view, tab, feeds: { ...view.feeds, [tab]: feed } }));
    fetchPage({ kind: "tab", viewId: view.id, tab }, feed);
  };

  const openChannel = (channel: ChannelRef) => {
    const view: SearchView = {
      id: nextId.current++,
      kind: "channel",
      ...channel,
      tab: "videos",
      feeds: {},
    };
    push(view);
    loadTab(view, "videos");
  };

  const setChannelTab = (viewId: number, tab: ChannelTab) => {
    const view = viewsRef.current.find((v) => v.id === viewId);
    if (view?.kind !== "channel" || view.tab === tab) return;
    if (view.feeds[tab]) updateView(viewId, () => ({ ...view, tab }));
    else loadTab(view, tab);
  };

  const showVideo = (id: number, info: VideoInfo) =>
    updateView(id, (v) =>
      v.kind === "video"
        ? {
            ...v,
            probe: { state: "ready", info, options: videoOptions(info, settings.downloads) },
          }
        : v,
    );

  const showPlaylist = (id: number, info: PlaylistInfo) => {
    playlist.open(info, { kind: "search" });
    updateView(id, (v) => (v.kind === "playlist" ? { ...v, status: "ready", error: null } : v));
  };

  /** Сведения для экрана видео или плейлиста; ссылка могла оказаться не тем, чем казалась. */
  const probeView = (id: number, url: string) => {
    probeCached(url).then(
      (link) => {
        if (!isOpen(id)) return;
        const view = viewsRef.current.find((v) => v.id === id);
        if (link.kind === "playlist") {
          if (view?.kind === "video") {
            updateView(id, () => ({
              id,
              kind: "playlist",
              url,
              title: link.title,
              status: "loading",
              error: null,
            }));
          }
          showPlaylist(id, link);
          return;
        }
        if (view?.kind === "playlist") {
          updateView(id, () => ({
            id,
            kind: "video",
            url,
            title: link.title,
            thumbnail: link.thumbnail,
            probe: { state: "loading" },
            dir: null,
            name: "",
          }));
        }
        showVideo(id, link);
      },
      (error: unknown) => {
        if (!isOpen(id)) return;
        updateView(id, (v) => {
          if (v.kind === "video") return { ...v, probe: { state: "error", error } };
          if (v.kind === "playlist") return { ...v, status: "error", error };
          return v;
        });
      },
    );
  };

  const openVideo = (video: VideoRef) => {
    const id = nextId.current++;
    push({ id, kind: "video", ...video, probe: { state: "loading" }, dir: null, name: "" });
    probeView(id, video.url);
  };

  const openPlaylist = (ref: PlaylistRef) => {
    const id = nextId.current++;
    push({ id, kind: "playlist", ...ref, status: "loading", error: null });
    probeView(id, ref.url);
  };

  const retry = (viewId: number | null) => {
    if (viewId === null) {
      search(query);
      return;
    }
    const view = viewsRef.current.find((v) => v.id === viewId);
    if (!view) return;
    if (view.kind === "channel") {
      loadTab(view, view.tab);
    } else if (view.kind === "video") {
      updateView(viewId, () => ({ ...view, probe: { state: "loading" } }));
      probeView(viewId, view.url);
    } else {
      updateView(viewId, () => ({ ...view, status: "loading", error: null }));
      probeView(viewId, view.url);
    }
  };

  const back = () => {
    const top = viewsRef.current.at(-1);
    if (!top) return;
    if (top.kind === "playlist") playlist.close();
    commit(viewsRef.current.slice(0, -1));
  };

  const setVideoOptions = (viewId: number, patch: Partial<FormatOptions>) =>
    updateView(viewId, (v) =>
      v.kind === "video" && v.probe.state === "ready"
        ? { ...v, probe: { ...v.probe, options: { ...v.probe.options, ...patch } } }
        : v,
    );

  const setVideoFile = (viewId: number, patch: { dir?: string | null; name?: string }) =>
    updateView(viewId, (v) => (v.kind === "video" ? { ...v, ...patch } : v));

  const value = {
    query,
    results,
    views,
    // «Закрыть» и «Скачать» в виде плейлиста закрывают и его экран.
    playlist: { ...playlist, close: back },
    search,
    loadMore,
    retry,
    openChannel,
    setChannelTab,
    openVideo,
    setVideoOptions,
    setVideoFile,
    openPlaylist,
    back,
  };
  return <SearchContext.Provider value={value}>{children}</SearchContext.Provider>;
}
