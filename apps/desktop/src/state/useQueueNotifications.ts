import type { Job } from "@ytd/shared";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";

import { api, describeError } from "../lib/api";
import { log } from "../lib/logger";
import { type RunSummary, summarizeRun } from "../lib/notify";
import { useDownloadErrorText } from "../lib/useErrorText";
import { isActive } from "./jobs-context";
import { useSettings } from "./settings-context";

/**
 * Системное уведомление, когда в очереди не осталось активных загрузок (GEN-5): одно на весь
 * «прогон», а не на каждое видео — плейлист из сотни видео иначе засыпал бы уведомлениями.
 * Пока окно приложения активно, Rust уведомление не показывает.
 */
export function useQueueNotifications(jobs: Job[]): void {
  const { t } = useTranslation();
  const { settings } = useSettings();
  const downloadText = useDownloadErrorText();
  /** Задачи, побывавшие активными с тех пор, как очередь в последний раз опустела. */
  const run = useRef(new Set<number>());
  const enabled = settings.notifications;

  useEffect(() => {
    const active = jobs.filter((j) => isActive(j.status));
    for (const j of active) run.current.add(j.id);
    if (active.length > 0 || run.current.size === 0) return;

    const summary = summarizeRun(jobs, run.current);
    run.current = new Set();
    if (!summary || !enabled) return;

    const { title, body } = message(summary);
    api
      .notify(title, body)
      .catch((e: unknown) => log("warn", `notify failed: ${describeError(e)}`));

    function message(s: RunSummary): { title: string; body: string } {
      if (s.kind === "one") {
        return s.failed
          ? { title: t("notify.failedOne"), body: `${s.title} — ${downloadText(s.failed)}` }
          : { title: t("notify.doneOne"), body: s.title };
      }
      const counts = [
        s.done > 0 ? t("notify.done", { count: s.done }) : null,
        s.failed > 0 ? t("notify.failed", { count: s.failed }) : null,
        s.existing > 0 ? t("notify.existing", { count: s.existing }) : null,
      ].filter(Boolean);
      const text = counts.join(" · ");
      const lines = [
        s.playlist ? t("notify.playlist", { title: s.playlist }) : null,
        // «Готово: 3 · с ошибкой: 1» — с заглавной только начало строки.
        text.charAt(0).toLocaleUpperCase() + text.slice(1),
      ];
      return {
        title: s.failed > 0 ? t("notify.manyWithErrors") : t("notify.many"),
        body: lines.filter(Boolean).join("\n"),
      };
    }
  }, [jobs, enabled, t, downloadText]);
}
