import type { Job, JobGroup } from "@ytd/shared";
import { ChevronDown, ChevronRight, Download, ListVideo } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { JobRow } from "../components/JobRow";
import { PageHeader } from "../components/PageHeader";
import { isActive, useJobs } from "../state/jobs-context";
import styles from "./QueuePage.module.css";

/** Подряд идущие задачи одного плейлиста — вместе; остальные — по одной. */
type Block = { group: JobGroup; jobs: Job[] } | { group: null; jobs: [Job] };

function blocks(jobs: Job[]): Block[] {
  const out: Block[] = [];
  for (const job of jobs) {
    const group = job.request.group ?? null;
    const last = out.at(-1);
    if (group && last?.group?.id === group.id) last.jobs.push(job);
    else if (group) out.push({ group, jobs: [job] });
    else out.push({ group: null, jobs: [job] });
  }
  return out;
}

/** Очередь загрузок (DL-6): прогресс, отмена, повтор, открыть файл; итог по плейлисту (PL-7). */
export function QueuePage() {
  const { t } = useTranslation();
  const { jobs, clearFinished } = useJobs();
  const finished = jobs.some((j) => !isActive(j.status) && j.status !== "failed");
  // Новые сверху; внутри плейлиста — по порядку скачивания.
  const ordered = blocks(jobs).reverse();

  return (
    <div className={styles.page}>
      <div className={styles.header}>
        <PageHeader title={t("pages.queue.title")} />
        {finished && (
          <button type="button" onClick={() => void clearFinished()}>
            {t("pages.queue.clearFinished")}
          </button>
        )}
      </div>

      {jobs.length === 0 ? (
        <div className={styles.empty}>
          <Download size={40} strokeWidth={1.5} />
          <p>{t("pages.queue.empty")}</p>
          <Link to="/links">{t("pages.queue.goLinks")}</Link>
        </div>
      ) : (
        <ul className={styles.list}>
          {ordered.map((block) =>
            block.group ? (
              <GroupBlock key={block.group.id} group={block.group} jobs={block.jobs} />
            ) : (
              <JobRow key={block.jobs[0].id} job={block.jobs[0]} />
            ),
          )}
        </ul>
      )}
    </div>
  );
}

/** Плейлист в очереди: заголовок с итогом (сколько готово, недоступно, с ошибкой) и его задачи. */
function GroupBlock({ group, jobs }: { group: JobGroup; jobs: Job[] }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(true);

  let done = 0;
  let existing = 0;
  let unavailable = 0;
  let failed = 0;
  let canceled = 0;
  let active = 0;
  for (const job of jobs) {
    if (job.status === "done") done++;
    else if (job.status === "skipped") existing++;
    else if (job.status === "canceled") canceled++;
    else if (isActive(job.status)) active++;
    else if (job.error && UNAVAILABLE.has(job.error.kind)) unavailable++;
    else failed++;
  }
  const summary = [
    t("pages.queue.groupDone", { count: done, total: jobs.length }),
    existing > 0 ? t("pages.queue.groupExisting", { count: existing }) : null,
    unavailable > 0 ? t("pages.queue.groupUnavailable", { count: unavailable }) : null,
    failed > 0 ? t("pages.queue.groupFailed", { count: failed }) : null,
    canceled > 0 ? t("pages.queue.groupCanceled", { count: canceled }) : null,
    active > 0 ? t("pages.queue.groupActive", { count: active }) : null,
  ].filter(Boolean);

  return (
    <li className={styles.group}>
      <button
        type="button"
        className={styles.groupHead}
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
      >
        {open ? <ChevronDown size={18} /> : <ChevronRight size={18} />}
        <ListVideo size={18} />
        <span className={styles.groupTitle} title={group.title}>
          {t("pages.queue.group", { title: group.title })}
        </span>
        <span className={styles.groupSummary}>{summary.join(" · ")}</span>
      </button>
      {open && (
        <ul className={styles.groupList}>
          {jobs.map((job) => (
            <JobRow key={job.id} job={job} />
          ))}
        </ul>
      )}
    </li>
  );
}

/** Ошибки из-за самого видео (приватное, удалённое…) — в итоге отдельно от остальных. */
const UNAVAILABLE = new Set<string>([
  "unavailable",
  "ageRestricted",
  "loginRequired",
  "live",
  "playlist",
]);
