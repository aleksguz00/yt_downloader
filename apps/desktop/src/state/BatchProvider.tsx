import type { FormatOptions, Settings, VideoInfo } from "@ytd/shared";
import { type ReactNode, useRef, useState } from "react";

import { api } from "../lib/api";
import { linkKey } from "../lib/links";
import { snapQuality } from "../lib/options";
import {
  type AddResult,
  BatchContext,
  type BatchItem,
  type ItemPatch,
  type ItemProbe,
} from "./batch-context";
import { useSettings } from "./settings-context";

/**
 * Сколько ссылок одновременно отдавать yt-dlp за сведениями. Каждая — отдельный процесс
 * на ~4 с; больше не быстрее (упираемся в YouTube), а компьютер нагружается заметно.
 */
const PROBE_PARALLEL = 3;

/**
 * Список ссылок (этап 4). Живёт выше роутера: не теряется при смене вкладки,
 * а сведения о видео продолжают подгружаться в фоне.
 */
export function BatchProvider({ children }: { children: ReactNode }) {
  const { settings } = useSettings();
  // Источник правды — ref: подгрузка сведений идёт асинхронно и должна видеть
  // актуальный список, а не тот, что был при запуске. State — только для перерисовки.
  const itemsRef = useRef<BatchItem[]>([]);
  const nextId = useRef(1);
  const [items, setItems] = useState<BatchItem[]>([]);
  const [options, setOptionsState] = useState<FormatOptions>(() => defaultsFrom(settings));
  const [dir, setDir] = useState<string | null>(null);

  const commit = (next: BatchItem[]) => {
    itemsRef.current = next;
    setItems(next);
  };

  /** Запускает получение сведений для ждущих элементов, пока есть свободные места. */
  const pump = () => {
    const current = itemsRef.current;
    const free = PROBE_PARALLEL - current.filter((i) => i.probe.state === "loading").length;
    const start = current.filter((i) => i.probe.state === "waiting").slice(0, Math.max(0, free));
    if (start.length === 0) return;
    const ids = new Set(start.map((i) => i.id));
    commit(current.map((i) => (ids.has(i.id) ? { ...i, probe: { state: "loading" } } : i)));
    for (const item of start) {
      api.probeUrl(item.url).then(
        (link) =>
          finish(
            item.id,
            link.kind === "video"
              ? { state: "ready", info: link }
              : { state: "playlist", info: link },
          ),
        (error: unknown) => finish(item.id, { state: "error", error }),
      );
    }
  };

  const finish = (id: number, probe: ItemProbe) => {
    // Элемент могли удалить, пока шёл запрос, — тогда результат никому не нужен.
    commit(
      itemsRef.current.map((i) =>
        i.id === id && i.probe.state === "loading" ? { ...i, probe } : i,
      ),
    );
    pump();
  };

  /** Первая ссылка в пустой список — общие настройки берутся заново из настроек приложения. */
  const startList = (preset?: { options: FormatOptions; dir: string | null }) => {
    if (itemsRef.current.length > 0) return;
    setOptionsState(
      preset
        ? { ...preset.options, maxHeight: snapQuality(preset.options.maxHeight) }
        : defaultsFrom(settings),
    );
    setDir(preset?.dir ?? null);
  };

  const newItem = (url: string, probe: ItemProbe): BatchItem => ({
    id: nextId.current++,
    url,
    key: linkKey(url),
    probe,
    mode: null,
    name: "",
    dir: null,
  });

  const add = (urls: string[]): AddResult => {
    startList();
    const seen = new Set(itemsRef.current.map((i) => i.key));
    const fresh: BatchItem[] = [];
    for (const url of urls) {
      const item = newItem(url, { state: "waiting" });
      if (seen.has(item.key)) continue;
      seen.add(item.key);
      fresh.push(item);
    }
    commit([...itemsRef.current, ...fresh]);
    pump();
    return { added: fresh.length, duplicates: urls.length - fresh.length };
  };

  const addPreviewed = (
    info: VideoInfo,
    preset: { options: FormatOptions; dir: string | null; name: string },
  ) => {
    startList(preset);
    const item = { ...newItem(info.url, { state: "ready", info }), name: preset.name };
    if (itemsRef.current.some((i) => i.key === item.key)) return;
    commit([...itemsRef.current, item]);
  };

  const remove = (ids: number[]) => {
    const drop = new Set(ids);
    commit(itemsRef.current.filter((i) => !drop.has(i.id)));
    pump(); // удалили загружающийся — освободилось место
  };

  const value = {
    items,
    options,
    dir,
    add,
    addPreviewed,
    update: (id: number, patch: ItemPatch) =>
      commit(itemsRef.current.map((i) => (i.id === id ? { ...i, ...patch } : i))),
    retry: (ids: number[]) => {
      const again = new Set(ids);
      commit(
        itemsRef.current.map((i) =>
          again.has(i.id) && i.probe.state === "error" ? { ...i, probe: { state: "waiting" } } : i,
        ),
      );
      pump();
    },
    remove,
    setOptions: (patch: Partial<FormatOptions>) => setOptionsState((o) => ({ ...o, ...patch })),
    setDir,
    clear: () => commit([]),
  };
  return <BatchContext.Provider value={value}>{children}</BatchContext.Provider>;
}

function defaultsFrom(settings: Settings): FormatOptions {
  const d = settings.downloads;
  return {
    mode: d.mode,
    maxHeight: d.maxHeight,
    container: d.container,
    audioFormat: d.audioFormat,
    codec: d.codec,
  };
}
