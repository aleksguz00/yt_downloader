import { Download } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { JobRow } from "../components/JobRow";
import { PageHeader } from "../components/PageHeader";
import { isActive, useJobs } from "../state/jobs-context";
import styles from "./QueuePage.module.css";

/** Очередь загрузок (DL-6): прогресс, отмена, повтор, открыть файл. */
export function QueuePage() {
  const { t } = useTranslation();
  const { jobs, clearFinished } = useJobs();
  const finished = jobs.some((j) => !isActive(j.status) && j.status !== "failed");
  // Новые сверху.
  const ordered = [...jobs].reverse();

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
          {ordered.map((job) => (
            <JobRow key={job.id} job={job} />
          ))}
        </ul>
      )}
    </div>
  );
}
