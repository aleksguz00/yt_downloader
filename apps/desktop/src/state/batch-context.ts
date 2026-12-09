import type { DownloadMode, FormatOptions, PlaylistInfo, VideoInfo } from "@ytd/shared";
import { createContext, useContext } from "react";

export type ItemProbe =
  /** Ждёт своей очереди на получение сведений. */
  | { state: "waiting" }
  | { state: "loading" }
  /** `error` — как пришло из Rust; переводится при показе. */
  | { state: "error"; error: unknown }
  | { state: "ready"; info: VideoInfo }
  /** Ссылка на плейлист — открывается своим видом (BATCH-6). */
  | { state: "playlist"; info: PlaylistInfo };

/** Одна ссылка списка (BATCH-2…BATCH-4). */
export interface BatchItem {
  /** Номер внутри списка (не id задачи в очереди). */
  id: number;
  url: string;
  /** Ключ для поиска повторов — см. `linkKey`. */
  key: string;
  probe: ItemProbe;
  /** Свой режим; `null` — общий режим списка. */
  mode: DownloadMode | null;
  /** Своё имя файла; пусто — название видео. */
  name: string;
  /** Своя папка; `null` — общая папка списка. */
  dir: string | null;
}

/** Что можно поменять у одного элемента. */
export type ItemPatch = Partial<Pick<BatchItem, "mode" | "name" | "dir">>;

export interface AddResult {
  added: number;
  /** Ссылки, которые уже были в списке. */
  duplicates: number;
}

export interface BatchContextValue {
  items: BatchItem[];
  /** Общие настройки формата для всего списка. */
  options: FormatOptions;
  /** Общая папка; `null` — по умолчанию из настроек. */
  dir: string | null;
  /** Добавить ссылки в конец списка (повторы пропускаются) и начать получать сведения. */
  add: (urls: string[]) => AddResult;
  /** Перенести в список видео, уже открытое на странице (с его настройками). */
  addPreviewed: (
    info: VideoInfo,
    preset: { options: FormatOptions; dir: string | null; name: string },
  ) => void;
  update: (id: number, patch: ItemPatch) => void;
  /** Получить сведения заново (у элементов с ошибкой). */
  retry: (ids: number[]) => void;
  remove: (ids: number[]) => void;
  setOptions: (patch: Partial<FormatOptions>) => void;
  setDir: (dir: string | null) => void;
  clear: () => void;
}

export const BatchContext = createContext<BatchContextValue | null>(null);

export function useBatch(): BatchContextValue {
  const ctx = useContext(BatchContext);
  if (!ctx) throw new Error("useBatch must be used inside <BatchProvider>");
  return ctx;
}

/** Режим элемента с учётом общего. */
export function itemMode(item: BatchItem, options: FormatOptions): DownloadMode {
  return item.mode ?? options.mode;
}
