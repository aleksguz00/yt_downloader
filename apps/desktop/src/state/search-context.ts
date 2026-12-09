import type { ChannelTab, FormatOptions, SearchQuery } from "@ytd/shared";
import { createContext, useContext } from "react";

import type { Feed } from "../lib/feed";
import type { Probe } from "./links-context";
import type { PlaylistContextValue } from "./playlist-context";

/** Экран поверх выдачи поиска; «Назад» возвращает к предыдущему (SRCH-4, SRCH-5). */
export type SearchView =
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

/** Что нужно, чтобы открыть экран: всё это уже есть в карточке выдачи. */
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

export interface SearchContextValue {
  /** Последний запрос вместе с фильтрами (SRCH-3). */
  query: SearchQuery;
  /** Выдача; `null` — ещё ничего не искали. */
  results: Feed | null;
  /** Экраны поверх выдачи, последний — сверху. */
  views: SearchView[];
  /** Плейлист, открытый из поиска, — свой, не тот, что на странице «Ссылки». */
  playlist: PlaylistContextValue;
  /** Искать. Пустой текст — только запомнить фильтры. */
  search: (query: SearchQuery) => void;
  /** Следующая страница (SRCH-2): выдачи (`null`) или открытой вкладки канала. */
  loadMore: (viewId: number | null) => void;
  /** Загрузить заново после ошибки: выдачу (`null`) или экран. */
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

export const SearchContext = createContext<SearchContextValue | null>(null);

export function useSearch(): SearchContextValue {
  const ctx = useContext(SearchContext);
  if (!ctx) throw new Error("useSearch must be used inside <SearchProvider>");
  return ctx;
}
