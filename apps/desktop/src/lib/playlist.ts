// Плейлист (этап 5): сортировка, выбор диапазоном, шаблоны имён.
// Имена файлов по шаблону считает ядро (команда playlist_plan) — здесь только то,
// что нужно интерфейсу до этого.

import type { PlaylistEntry } from "@ytd/shared";

/**
 * Порядок скачивания (PL-3). `reverse` — исходный задом наперёд; `manual` — после
 * перетаскивания; у `title`, `duration`, `date` есть ещё направление.
 */
export type SortKey = "original" | "reverse" | "title" | "duration" | "date" | "manual";

/** Пункты выбора сортировки (`manual` появляется сам, когда видео перетащили). */
export const SORT_KEYS: SortKey[] = ["original", "reverse", "title", "duration", "date"];

/** Сортировки, у которых есть направление «по возрастанию / по убыванию». */
export function hasDirection(key: SortKey): boolean {
  return key === "title" || key === "duration" || key === "date";
}

/** Готовые шаблоны имён (PL-4); `custom` — свой текст. */
export type NamePreset = "title" | "number" | "numberTitle" | "custom";

export const NAME_PRESETS: NamePreset[] = ["numberTitle", "title", "number", "custom"];

export const PRESET_TEMPLATE: Record<Exclude<NamePreset, "custom">, string> = {
  title: "{title}",
  number: "{n}",
  numberTitle: "{n} - {title}",
};

/** Переменные шаблона — подсказка под полем. */
export const TEMPLATE_VARS = ["{n}", "{title}", "{channel}", "{date}", "{id}", "{playlist}"];

/**
 * Новый порядок видео (их `index`). Сортировка устойчивая: при равенстве — порядок
 * плейлиста. Видео без длительности или даты — в конце при любом направлении.
 */
export function sortEntries(
  entries: PlaylistEntry[],
  key: SortKey,
  desc: boolean,
  lang: string,
): number[] {
  const byIndex = [...entries].sort((a, b) => a.index - b.index);
  const sign = desc ? -1 : 1;
  const nullsLast = (a: number | null, b: number | null) => {
    if (a === null || b === null) return a === b ? 0 : a === null ? 1 : -1;
    return sign * (a - b);
  };
  const collator = new Intl.Collator(lang, { numeric: true, sensitivity: "base" });
  let sorted: PlaylistEntry[];
  switch (key) {
    case "original":
    case "manual":
      sorted = byIndex;
      break;
    case "reverse":
      sorted = byIndex.reverse();
      break;
    case "title":
      sorted = byIndex.sort((a, b) => sign * collator.compare(a.title, b.title));
      break;
    case "duration":
      sorted = byIndex.sort((a, b) => nullsLast(a.duration, b.duration));
      break;
    case "date":
      sorted = byIndex.sort((a, b) => nullsLast(a.approxTimestamp, b.approxTimestamp));
      break;
  }
  return sorted.map((e) => e.index);
}

/** Переставляет элемент `item` на место `to` (позиция в списке без него самого). */
export function moveItem(order: number[], item: number, to: number): number[] {
  const rest = order.filter((i) => i !== item);
  const at = Math.max(0, Math.min(to, rest.length));
  return [...rest.slice(0, at), item, ...rest.slice(at)];
}

/**
 * Номера плейлиста из текста «1-10, 15, 20-» (PL-2). `20-` — до конца, `-5` — с начала.
 * Номера за пределами плейлиста отбрасываются. `null` — текст не разобрать.
 */
export function parseRange(text: string, max: number): Set<number> | null {
  const result = new Set<number>();
  // «1 - 10» → «1-10», чтобы пробелы разделяли только части.
  const parts = text
    .replace(/\s*[-–—]\s*/g, "-")
    .split(/[\s,;]+/)
    .filter(Boolean);
  if (parts.length === 0) return null;
  for (const part of parts) {
    const m = /^(\d*)(-?)(\d*)$/.exec(part);
    if (!m) return null;
    const [, a = "", dash = "", b = ""] = m;
    if (!a && !b) return null;
    let from = a ? Number(a) : 1;
    let to = dash ? (b ? Number(b) : max) : from;
    if (from > to) [from, to] = [to, from];
    for (let n = Math.max(1, from); n <= Math.min(max, to); n++) result.add(n);
  }
  return result;
}

/** Ведущие нули: столько цифр, сколько у последнего номера, но не меньше двух (`01`). */
export function numberWidth(count: number, pad: boolean): number {
  return pad ? Math.max(2, String(count).length) : 0;
}

/** Можно ли скачать видео (не приватное, не удалённое, не трансляция). */
export function isDownloadable(entry: PlaylistEntry): boolean {
  return entry.problem === null;
}

/** Общая длительность в секундах; `unknown` — у скольких видео она не известна. */
export function totalDuration(entries: PlaylistEntry[]): { seconds: number; unknown: number } {
  let seconds = 0;
  let unknown = 0;
  for (const e of entries) {
    if (e.duration === null) unknown++;
    else seconds += e.duration;
  }
  return { seconds, unknown };
}
