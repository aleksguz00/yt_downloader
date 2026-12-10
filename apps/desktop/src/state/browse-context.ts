import type { ChannelTab, FeedSource, FormatOptions } from "@ytd/shared";
import { createContext, useContext } from "react";

import type { Feed } from "../lib/feed";
import type { Probe } from "./links-context";
import type { PlaylistContextValue } from "./playlist-context";

/** Экран поверх ленты; «Назад» возвращает к предыдущему (SRCH-4, SRCH-5). */
export type BrowseView =
  | {
      id: number;
      kind: "channel";
      url: string;
      title: string;
      avatar: string | null;
      tab: ChannelTab;
      /** Вкладки, которые уже открывали: при переключении назад — без новой загрузки. */
      feeds: Partial<Record<ChannelTab, Feed>>;
    }
  | {
      /** «Скачать…»: подробная форма одного видео, как на странице «Ссылки». */
      id: number;
      kind: "video";
      url: string;
      title: string;
      thumbnail: string | null;
      probe: Probe;
      /** Своя папка; `null` — по умолчанию. */
      dir: string | null;
      /** Своё имя файла; пусто — название видео. */
      name: string;
    }
  | {
      /** Плейлист или все видео канала; готовый — в `playlist.current`. */
      id: number;
      kind: "playlist";
      url: string;
      title: string;
      status: "loading" | "ready" | "error";
      error: unknown;
    };

/** Что нужно, чтобы открыть экран: всё это уже есть в карточке ленты. */
export interface ChannelRef {
  url: string;
  title: string;
  avatar: string | null;
}
export interface VideoRef {
  url: string;
  title: string;
  thumbnail: string | null;
}
export interface PlaylistRef {
  url: string;
  title: string;
}

/**
 * Просмотр лент карточками: лента верхнего уровня (выдача поиска или раздел аккаунта)
 * и экраны поверх неё — канал, «Скачать…», плейлист. Своё у страниц «Поиск» и «Аккаунт»:
 * страница передаёт его карточкам через `BrowseContext`.
 */
export interface BrowseContextValue {
  /** Открытая лента верхнего уровня; `null` — ещё ничего не открыто. */
  feed: Feed | null;
  /** Экраны поверх ленты, последний — сверху. */
  views: BrowseView[];
  /** Открытый отсюда плейлист — свой, не тот, что на странице «Ссылки». */
  playlist: PlaylistContextValue;
  /** Следующая страница (SRCH-2): ленты верхнего уровня (`null`) или открытой вкладки канала. */
  loadMore: (viewId: number | null) => void;
  /** Загрузить заново после ошибки: ленту верхнего уровня (`null`) или экран. */
  retry: (viewId: number | null) => void;
  openChannel: (channel: ChannelRef) => void;
  setChannelTab: (viewId: number, tab: ChannelTab) => void;
  openVideo: (video: VideoRef) => void;
  setVideoOptions: (viewId: number, patch: Partial<FormatOptions>) => void;
  setVideoFile: (viewId: number, patch: { dir?: string | null; name?: string }) => void;
  openPlaylist: (playlist: PlaylistRef) => void;
  /** Закрыть верхний экран. */
  back: () => void;
}

/** То, чем владелец (поиск, аккаунт) управляет лентами верхнего уровня. */
export interface BrowseState extends BrowseContextValue {
  /**
   * Показать ленту `key` (у поиска — выдача, у аккаунта — раздел).
   * `keep` — уже загруженная показывается как есть; `reload` — загрузить заново (кэш
   * допустим); `refresh` — заново и мимо кэша («Обновить»).
   */
  show: (key: string, source: FeedSource, mode?: "keep" | "reload" | "refresh") => void;
  /** Закрыть все экраны поверх ленты. */
  closeAll: () => void;
  /** Забыть все ленты и закрыть экраны (вход в аккаунт или выход). */
  reset: () => void;
}

export const BrowseContext = createContext<BrowseContextValue | null>(null);

export function useBrowse(): BrowseContextValue {
  const ctx = useContext(BrowseContext);
  if (!ctx) throw new Error("useBrowse must be used inside <BrowseContext.Provider>");
  return ctx;
}
