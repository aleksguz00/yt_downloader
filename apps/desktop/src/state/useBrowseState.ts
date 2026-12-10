import type { ChannelTab, FeedSource, FormatOptions, PlaylistInfo, VideoInfo } from "@ytd/shared";
import { useRef, useState } from "react";

import { feedPageCached, forgetFeed, probeCached } from "../lib/cache";
import { type Feed, loadingMore, newFeed, PAGE_SIZE, withError, withPage } from "../lib/feed";
import { videoOptions } from "../lib/options";
import type { BrowseState, BrowseView, ChannelRef, PlaylistRef, VideoRef } from "./browse-context";
import { useSettings } from "./settings-context";
import { usePlaylistState } from "./usePlaylistState";

/** Чью ленту обновляет пришедшая страница. `gen` — какой загрузки ленты этот ответ. */
type FeedTarget =
  { kind: "root"; key: string; gen: number } | { kind: "tab"; viewId: number; tab: ChannelTab };

/**
 * Ленты и экраны поверх них (этапы 6–7). Владелец (поиск, аккаунт) живёт выше роутера:
 * открытое не теряется при смене вкладки, а начатая загрузка продолжается.
 */
export function useBrowseState(): BrowseState {
  const { settings } = useSettings();
  const playlist = usePlaylistState();
  // Источник правды — ref: ответы приходят асинхронно и должны видеть актуальное состояние
  // (закрытый экран или сброшенная лента просто игнорируют свой ответ). State — для перерисовки.
  const rootsRef = useRef<Record<string, Feed>>({});
  const [roots, setRoots] = useState<Record<string, Feed>>({});
  const activeRef = useRef<string | null>(null);
  const [active, setActive] = useState<string | null>(null);
  const viewsRef = useRef<BrowseView[]>([]);
  const [views, setViews] = useState<BrowseView[]>([]);
  const nextId = useRef(1);
  // Номер загрузки каждой ленты: ответ на прежнюю загрузку не должен перетереть новую.
  // Номера не повторяются, поэтому после сброса старые ответы тоже не подойдут.
  const gens = useRef(new Map<string, number>());
  const nextGen = useRef(1);

  const commit = (next: BrowseView[]) => {
    viewsRef.current = next;
    setViews(next);
  };
  const commitRoots = (next: Record<string, Feed>) => {
    rootsRef.current = next;
    setRoots(next);
  };
  const updateView = (id: number, fn: (v: BrowseView) => BrowseView) =>
    commit(viewsRef.current.map((v) => (v.id === id ? fn(v) : v)));
  const push = (view: BrowseView) => commit([...viewsRef.current, view]);
  const isOpen = (id: number) => viewsRef.current.some((v) => v.id === id);

  const updateFeed = (target: FeedTarget, fn: (f: Feed) => Feed) => {
    if (target.kind === "root") {
      const feed = rootsRef.current[target.key];
      if (feed && gens.current.get(target.key) === target.gen) {
        commitRoots({ ...rootsRef.current, [target.key]: fn(feed) });
      }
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

  const loadRoot = (key: string, source: FeedSource) => {
    const gen = nextGen.current++;
    gens.current.set(key, gen);
    const feed = newFeed(source);
    commitRoots({ ...rootsRef.current, [key]: feed });
    fetchPage({ kind: "root", key, gen }, feed);
  };

  const show: BrowseState["show"] = (key, source, mode = "keep") => {
    activeRef.current = key;
    setActive(key);
    if (mode === "refresh") forgetFeed(source);
    if (mode !== "keep" || !rootsRef.current[key]) loadRoot(key, source);
  };

  const closeAll = () => {
    playlist.close();
    commit([]);
  };

  const reset = () => {
    closeAll();
    gens.current.clear();
    commitRoots({});
    activeRef.current = null;
    setActive(null);
  };

  const canLoadMore = (f: Feed | undefined): f is Feed =>
    f !== undefined && f.status === "ready" && f.hasMore && f.more !== "loading";

  const loadMore = (viewId: number | null) => {
    if (viewId === null) {
      const key = activeRef.current;
      const current = key === null ? undefined : rootsRef.current[key];
      const gen = key === null ? undefined : gens.current.get(key);
      if (key === null || gen === undefined || !canLoadMore(current)) return;
      const feed = loadingMore(current);
      commitRoots({ ...rootsRef.current, [key]: feed });
      fetchPage({ kind: "root", key, gen }, feed);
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
  const loadTab = (view: Extract<BrowseView, { kind: "channel" }>, tab: ChannelTab) => {
    const feed = newFeed({ kind: "channel", url: view.url, tab });
    updateView(view.id, () => ({ ...view, tab, feeds: { ...view.feeds, [tab]: feed } }));
    fetchPage({ kind: "tab", viewId: view.id, tab }, feed);
  };

  const openChannel = (channel: ChannelRef) => {
    const view: BrowseView = {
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
    playlist.open(info, { kind: "browse" });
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
      const key = activeRef.current;
      const feed = key === null ? undefined : rootsRef.current[key];
      if (key !== null && feed) loadRoot(key, feed.source);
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

  return {
    feed: active === null ? null : (roots[active] ?? null),
    views,
    // «Закрыть» и «Скачать» в виде плейлиста закрывают и его экран.
    playlist: { ...playlist, close: back },
    show,
    closeAll,
    reset,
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
}
