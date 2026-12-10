import type { HistoryEntry, JobGroup } from "@ytd/shared";

export type HistoryFilter = "all" | "done" | "failed";

/** Строка истории: одна загрузка или все видео одного плейлиста (по `group.id`). */
export interface HistoryBlock {
  key: string;
  group: JobGroup | null;
  /** В порядке скачивания (старые сверху). */
  entries: HistoryEntry[];
  /** Время последней загрузки блока — по нему блок попадает в свой день. */
  finishedAt: number;
}

/** Имя файла из полного пути (Linux и Windows). */
export function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** Папка из полного пути файла. */
export function dirName(path: string): string {
  const i = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return i > 0 ? path.slice(0, i) : path;
}

/** Запись можно скачать заново: ошибка или файла больше нет. */
export function canRetry(entry: HistoryEntry): boolean {
  return entry.status === "failed" || entry.fileMissing;
}

/** Фильтр по статусу и строке поиска (название, ссылка, имя файла, плейлист). */
export function filterHistory(
  entries: HistoryEntry[],
  filter: HistoryFilter,
  query: string,
): HistoryEntry[] {
  const q = query.trim().toLowerCase();
  return entries.filter((e) => {
    if (filter !== "all" && e.status !== filter) return false;
    if (!q) return true;
    const haystack = [
      e.request.title,
      e.request.url,
      e.outputPath ? baseName(e.outputPath) : null,
      e.request.group?.title,
    ];
    return haystack.some((s) => s?.toLowerCase().includes(q));
  });
}

/**
 * Записи (новые сверху) → строки: видео одного плейлиста собираются вместе
 * на месте самого свежего из них, даже если между ними скачивалось что-то ещё.
 */
export function historyBlocks(entries: HistoryEntry[]): HistoryBlock[] {
  const blocks: HistoryBlock[] = [];
  const byGroup = new Map<string, HistoryBlock>();
  for (const entry of entries) {
    const group = entry.request.group ?? null;
    const existing = group ? byGroup.get(group.id) : undefined;
    if (existing) {
      existing.entries.push(entry);
      continue;
    }
    const block: HistoryBlock = {
      key: group ? `g:${group.id}` : `e:${entry.id}`,
      group,
      entries: [entry],
      finishedAt: entry.finishedAt,
    };
    if (group) byGroup.set(group.id, block);
    blocks.push(block);
  }
  for (const block of blocks) block.entries.reverse();
  return blocks;
}

/** Местный календарный день Unix-времени (секунды) — ключ для заголовков «Сегодня», «Вчера». */
export function dayKey(unixSeconds: number): string {
  const d = new Date(unixSeconds * 1000);
  return `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`;
}

/** Сколько дней назад этот день: 0 — сегодня, 1 — вчера. */
export function daysAgo(unixSeconds: number, nowMs = Date.now()): number {
  const day = new Date(unixSeconds * 1000);
  const now = new Date(nowMs);
  const start = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  return Math.round((start(now) - start(day)) / 86_400_000);
}
