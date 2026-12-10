import type { Job } from "@ytd/shared";
import {
  CircleAlert,
  CircleCheck,
  FileVideo,
  FolderOpen,
  ListVideo,
  Music,
  Play,
  RefreshCw,
  RotateCcw,
  Trash2,
  X,
} from "lucide-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

import { formatBytes, formatDuration } from "../lib/format";
import { useDownloadErrorText, useErrorText } from "../lib/useErrorText";
import { useDeps } from "../state/deps-context";
import { isActive, useJobs } from "../state/jobs-context";
import styles from "./JobRow.module.css";
import { ProgressBar } from "./ProgressBar";

const PP_KEY = {
  Merger: "merger",
  VideoRemuxer: "remux",
  VideoConvertor: "remux",
  ExtractAudio: "extractAudio",
  // Склейка плейлиста (crates/core/src/jobs.rs).
  Normalize: "normalize",
  Concat: "concat",
} as const;

/** Одна загрузка: превью, прогресс, действия. */
export function JobRow({ job }: { job: Job }) {
  const { t, i18n } = useTranslation();
  const jobs = useJobs();
  const errorText = useErrorText();
  const downloadText = useDownloadErrorText();
  const [error, setError] = useState<string | null>(null);
  const [showDetails, setShowDetails] = useState(false);
  const [showSkipped, setShowSkipped] = useState(false);
  const { request, status, progress } = job;
  const lang = i18n.language;
  const title = request.title ?? request.url;
  const fileName = job.outputPath?.split(/[\\/]/).pop();
  const merge = request.merge != null;
  // Склейка: какое видео плейлиста сейчас — «Видео 3 из 12».
  const part =
    progress.part !== null && progress.parts !== null
      ? { n: progress.part, of: progress.parts }
      : null;
  const partLabel = part ? t("jobs.part", { part: part.n, parts: part.of }) : null;
  // Общая доля по частям: готовые части + доля текущей.
  const overall = (fraction: number) => (part ? (part.n - 1 + fraction) / part.of : fraction);

  const act = (action: () => Promise<void>) => {
    setError(null);
    action().catch((e: unknown) => setError(errorText(e)));
  };

  let line: string;
  let bar: number | null | undefined; // undefined — без полосы
  switch (status) {
    case "queued":
      line = t("jobs.status.queued");
      break;
    case "downloading": {
      const started = progress.downloaded > 0 || progress.total !== null;
      if (!started) {
        line = [partLabel, t("jobs.preparing")].filter(Boolean).join(" · ");
        bar = part ? overall(0) : null;
        break;
      }
      const parts = [
        partLabel,
        progress.total !== null
          ? t("jobs.progress", {
              done: formatBytes(progress.downloaded, lang),
              total: formatBytes(progress.total, lang),
            })
          : formatBytes(progress.downloaded, lang),
      ];
      if (progress.speed) parts.push(t("jobs.speed", { speed: formatBytes(progress.speed, lang) }));
      if (progress.eta !== null) parts.push(t("jobs.eta", { time: formatDuration(progress.eta) }));
      line = parts.filter(Boolean).join(" · ");
      bar = progress.total ? overall(progress.downloaded / progress.total) : null;
      break;
    }
    case "processing": {
      const name = progress.postprocessor ?? "";
      const key = name in PP_KEY ? PP_KEY[name as keyof typeof PP_KEY] : "other";
      if (key === "normalize" && part) {
        line = t("jobs.pp.normalize", { part: part.n, parts: part.of });
        bar = overall(progress.ratio ?? 0);
      } else if (key === "concat") {
        line = t("jobs.pp.concat");
        bar = progress.ratio;
      } else {
        line = [partLabel, t(`jobs.pp.${key}`)].filter(Boolean).join(" · ");
        bar = part ? overall(1) : null;
      }
      break;
    }
    case "done":
      line = [t("jobs.status.done"), formatBytes(progress.downloaded, lang), fileName]
        .filter(Boolean)
        .join(" · ");
      break;
    case "skipped":
      line = [t("jobs.status.skipped"), fileName].filter(Boolean).join(" · ");
      break;
    case "failed":
      line = job.error ? downloadText(job.error.kind) : t("jobs.status.failed");
      break;
    case "canceled":
      line = t("jobs.status.canceled");
      break;
  }

  const Icon = merge ? ListVideo : request.options.mode === "audioOnly" ? Music : FileVideo;
  const tone = status === "failed" ? styles.bad : status === "done" ? styles.ok : styles.muted;

  return (
    <li className={styles.row}>
      <div className={styles.thumb}>
        {request.thumbnail ? (
          <img src={request.thumbnail} alt="" loading="lazy" />
        ) : (
          <Icon size={22} />
        )}
        {request.duration !== null && (
          <span className={styles.duration}>{formatDuration(request.duration)}</span>
        )}
      </div>

      <div className={styles.body}>
        <div className={styles.title} title={title}>
          {title}
        </div>
        <div className={`${styles.line} ${tone}`}>
          {status === "done" && <CircleCheck size={14} />}
          {status === "failed" && <CircleAlert size={14} />}
          <span>{line}</span>
          {status === "failed" && job.error && (
            <button
              type="button"
              className={styles.linkButton}
              onClick={() => setShowDetails((v) => !v)}
            >
              {showDetails ? t("jobs.hideDetails") : t("jobs.details")}
            </button>
          )}
        </div>
        {bar !== undefined && <ProgressBar value={bar} />}
        {showDetails && job.error && <pre className={styles.details}>{job.error.message}</pre>}
        {job.skipped.length > 0 && (
          <div className={`${styles.line} ${styles.warn}`}>
            <CircleAlert size={14} />
            <span>{t("jobs.skippedParts", { count: job.skipped.length })}</span>
            <button
              type="button"
              className={styles.linkButton}
              onClick={() => setShowSkipped((v) => !v)}
            >
              {showSkipped ? t("jobs.hideDetails") : t("jobs.details")}
            </button>
          </div>
        )}
        {showSkipped && (
          <ul className={styles.skipped}>
            {job.skipped.map((s, i) => (
              <li key={i}>
                {s.title} — {downloadText(s.reason)}
              </li>
            ))}
          </ul>
        )}
        {error && <div className={`${styles.line} ${styles.bad}`}>{error}</div>}
      </div>

      <div className={styles.actions}>
        {status === "failed" && job.error?.suggestUpdate && (
          <UpdateAndRetry id={job.id} onError={setError} />
        )}
        {isActive(status) && (
          <IconButton label={t("jobs.cancel")} onClick={() => act(() => jobs.cancel(job.id))}>
            <X size={18} />
          </IconButton>
        )}
        {status === "done" && (
          <IconButton label={t("jobs.open")} onClick={() => act(() => jobs.open(job.id))}>
            <Play size={18} />
          </IconButton>
        )}
        {(status === "done" || status === "skipped") && (
          <IconButton label={t("jobs.reveal")} onClick={() => act(() => jobs.reveal(job.id))}>
            <FolderOpen size={18} />
          </IconButton>
        )}
        {(status === "failed" || status === "canceled") && (
          <IconButton label={t("jobs.retry")} onClick={() => act(() => jobs.retry(job.id))}>
            <RotateCcw size={18} />
          </IconButton>
        )}
        {!isActive(status) && (
          <IconButton label={t("jobs.remove")} onClick={() => act(() => jobs.remove(job.id))}>
            <Trash2 size={18} />
          </IconButton>
        )}
      </div>
    </li>
  );
}

function IconButton({
  label,
  onClick,
  children,
}: {
  label: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button type="button" data-variant="icon" title={label} aria-label={label} onClick={onClick}>
      {children}
    </button>
  );
}

/** UPD-5: «Обновить yt-dlp и повторить» — при ошибках, которые обычно чинит свежий yt-dlp. */
function UpdateAndRetry({ id, onError }: { id: number; onError: (text: string) => void }) {
  const { t } = useTranslation();
  const deps = useDeps();
  const jobs = useJobs();
  const errorText = useErrorText();
  const [working, setWorking] = useState(false);
  const managed = deps.overview?.tools.find((s) => s.tool === "ytDlp")?.source === "managed";
  if (!managed) return null;
  // Компоненты меняются только при пустой очереди (иначе yt-dlp занят загрузкой).
  const locked = jobs.activeCount > 0;

  const run = async () => {
    setWorking(true);
    try {
      const overview = await deps.checkUpdates();
      const ytdlp = overview.tools.find((s) => s.tool === "ytDlp");
      if (ytdlp?.updateAvailable) await deps.install("ytDlp");
      await jobs.retry(id);
    } catch (e) {
      onError(errorText(e));
    } finally {
      setWorking(false);
    }
  };

  return (
    <button
      type="button"
      disabled={working || locked}
      title={locked ? t("jobs.waitDownloads") : undefined}
      onClick={() => void run()}
    >
      <RefreshCw size={16} className={working ? styles.spin : undefined} />
      {working ? t("jobs.updating") : t("jobs.updateAndRetry")}
    </button>
  );
}
