import type { DownloadErrorKind, Job } from "@ytd/shared";

/**
 * Итог «прогона» очереди — всего, что скачивалось с момента, как очередь перестала быть пустой,
 * до момента, как в ней не осталось активных загрузок (GEN-5).
 */
export type RunSummary =
  | { kind: "one"; title: string; failed: DownloadErrorKind | null }
  | {
      kind: "many";
      done: number;
      failed: number;
      existing: number;
      /** Все загрузки — из одного плейлиста: его название. */
      playlist: string | null;
    };

/**
 * Что сообщить, когда очередь опустела. `ids` — задачи, которые были активны в этом прогоне.
 * `null` — сообщать нечего: всё отменено пользователем или задачи убраны из списка.
 */
export function summarizeRun(jobs: Job[], ids: ReadonlySet<number>): RunSummary | null {
  const finished = jobs.filter(
    (j) =>
      ids.has(j.id) && (j.status === "done" || j.status === "failed" || j.status === "skipped"),
  );
  if (finished.length === 0) return null;

  const single = finished.length === 1 ? finished[0] : undefined;
  if (single) {
    return {
      kind: "one",
      title: single.request.title ?? single.request.url,
      failed: single.status === "failed" ? (single.error?.kind ?? "unknown") : null,
    };
  }

  const groups = new Set(finished.map((j) => j.request.group?.id ?? null));
  const first = finished[0]?.request.group ?? null;
  return {
    kind: "many",
    done: finished.filter((j) => j.status === "done").length,
    failed: finished.filter((j) => j.status === "failed").length,
    existing: finished.filter((j) => j.status === "skipped").length,
    playlist: groups.size === 1 && first ? first.title : null,
  };
}
