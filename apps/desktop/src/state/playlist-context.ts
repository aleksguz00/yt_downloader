import type { FormatOptions, PlaylistEntry, PlaylistInfo } from "@ytd/shared";
import { createContext, useContext } from "react";

import type { NamePreset, SortKey } from "../lib/playlist";

/** Как скачать плейлист (PL-4, PL-5). */
export interface PlaylistSettings {
  options: FormatOptions;
  /** Общая папка; `null` — по умолчанию из настроек. */
  dir: string | null;
  /** Отдельные файлы или один склеенный (PL-5, PL-6). */
  output: "files" | "merge";
  /** Отдельные файлы — в подпапку с названием плейлиста. */
  subfolder: boolean;
  preset: NamePreset;
  /** Свой шаблон (`preset === "custom"`). */
  custom: string;
  /** Ведущие нули в номере: `01`, `001`. */
  pad: boolean;
  /** Имя склеенного файла; пусто — название плейлиста. */
  mergedName: string;
}

/** Откуда открыт плейлист: «Закрыть» вернёт туда, а после «Скачать» элемент списка уберётся. */
export type PlaylistSource =
  | { kind: "links" }
  | { kind: "batch"; itemId: number }
  /** Из ленты карточек: поиск, канал, аккаунт (этапы 6–7). */
  | { kind: "browse" };

export interface OpenPlaylist {
  info: PlaylistInfo;
  /** Видео по `index`. */
  byIndex: Map<number, PlaylistEntry>;
  source: PlaylistSource;
  /** Порядок скачивания — `index` видео. */
  order: number[];
  /** Отмеченные (`index`); недоступные отметить нельзя. */
  selected: Set<number>;
  sort: SortKey;
  desc: boolean;
  settings: PlaylistSettings;
}

export interface PlaylistContextValue {
  current: OpenPlaylist | null;
  open: (
    info: PlaylistInfo,
    source: PlaylistSource,
    preset?: { options: FormatOptions; dir: string | null },
  ) => void;
  close: () => void;
  /** Отсортировать заново (PL-3). */
  sortBy: (key: SortKey, desc: boolean) => void;
  /** Свой порядок (перетаскивание) — сортировка становится «своей». */
  setOrder: (order: number[]) => void;
  setSelected: (selected: Set<number>) => void;
  update: (patch: Partial<PlaylistSettings>) => void;
  setOptions: (patch: Partial<FormatOptions>) => void;
}

export const PlaylistContext = createContext<PlaylistContextValue | null>(null);

export function usePlaylist(): PlaylistContextValue {
  const ctx = useContext(PlaylistContext);
  if (!ctx) throw new Error("usePlaylist must be used inside <PlaylistProvider>");
  return ctx;
}
