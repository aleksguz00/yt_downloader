import type { HistoryEntry } from "@ytd/shared";
import {
  ChevronDown,
  ChevronRight,
  CircleAlert,
  CircleCheck,
  Clock,
  FileQuestion,
  FileVideo,
  FolderOpen,
  History,
  ListVideo,
  Music,
  Play,
  RotateCcw,
  Trash2,
} from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { PageHeader } from "../components/PageHeader";
import { Segmented } from "../components/Segmented";
import { api, events } from "../lib/api";
import { formatBytes, formatDuration } from "../lib/format";
import {
  baseName,
  canRetry,
  dayKey,
  daysAgo,
  dirName,
  filterHistory,
  type HistoryBlock,
  type HistoryFilter,
  historyBlocks,
} from "../lib/history";
import { useDownloadErrorText, useErrorText } from "../lib/useErrorText";
import styles from "./HistoryPage.module.css";

/** Сколько строк (загрузок или плейлистов) показывать за раз. */
const PAGE = 50;

/** Общие действия со списком — строкам и плейлистам. */
interface Actions {
  /** Записи, поставленные снова в очередь: ждут результата. */
  pending: ReadonlySet<number>;
  retry: (ids: number[]) => Promise<void>;
  remove: (ids: number[]) => Promise<void>;
}

/** История загрузок (GEN-3): что, когда и куда скачано; открыть файл или папку; повтор. */
export function HistoryPage() {
  const { t, i18n } = useTranslation();
  const errorText = useErrorText();
  const [entries, setEntries] = useState<HistoryEntry[] | null>(null);
  const [loadError, setLoadError] = useState<unknown>(null);
  const [filter, setFilter] = useState<HistoryFilter>("all");
  const [query, setQuery] = useState("");
  const [limit, setLimit] = useState(PAGE);
  const [confirmClear, setConfirmClear] = useState(false);
  const [pending, setPending] = useState<ReadonlySet<number>>(new Set());
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    // Закончилась загрузка (или повтор записи) — запись встаёт наверх.
    const subscription = events.onHistoryEntry((entry) => {
      setEntries((prev) => (prev ? [entry, ...prev.filter((e) => e.id !== entry.id)] : prev));
      setPending((prev) => {
        if (!prev.has(entry.id)) return prev;
        const next = new Set(prev);
        next.delete(entry.id);
        return next;
      });
    });
    api
      .historyList()
      .then((list) => alive && setEntries(list))
      .catch((e: unknown) => alive && setLoadError(e));
    return () => {
      alive = false;
      void subscription.then((unlisten) => unlisten());
    };
  }, []);

  const actions: Actions = {
    pending,
    retry: async (ids) => {
      await api.historyRetry(ids);
      setPending((prev) => new Set([...prev, ...ids]));
    },
    remove: async (ids) => {
      await api.historyRemove(ids);
      setEntries((prev) => prev?.filter((e) => !ids.includes(e.id)) ?? prev);
    },
  };

  const clear = () => {
    setError(null);
    api
      .historyClear()
      .then(() => {
        setEntries([]);
        setConfirmClear(false);
      })
      .catch((e: unknown) => setError(errorText(e)));
  };

  const all = entries ?? [];
  const blocks = historyBlocks(filterHistory(all, filter, query));
  const shown = blocks.slice(0, limit);

  return (
    <div className={styles.page}>
      <div className={styles.header}>
        <PageHeader title={t("pages.history.title")} />
        {all.length > 0 &&
          (confirmClear ? (
            <div className={styles.confirm}>
              <span>{t("pages.history.clearConfirm")}</span>
              <button type="button" data-variant="primary" onClick={clear}>
                {t("pages.history.clear")}
              </button>
              <button type="button" onClick={() => setConfirmClear(false)}>
                {t("pages.history.cancel")}
              </button>
            </div>
          ) : (
            <button type="button" onClick={() => setConfirmClear(true)}>
              <Trash2 size={16} /> {t("pages.history.clear")}
            </button>
          ))}
      </div>

      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}

      {loadError !== null ? (
        <p className={styles.error} role="alert">
          {t("pages.history.loadFailed")}: {errorText(loadError)}
        </p>
      ) : entries === null ? (
        <p className={styles.muted}>{t("common.loading")}</p>
      ) : all.length === 0 ? (
        <div className={styles.empty}>
          <History size={40} strokeWidth={1.5} />
          <p>{t("pages.history.empty")}</p>
          <Link to="/search">{t("pages.history.goSearch")}</Link>
        </div>
      ) : (
        <>
          <div className={styles.toolbar}>
            <input
              type="text"
              className={styles.search}
              value={query}
              placeholder={t("pages.history.search")}
              aria-label={t("pages.history.search")}
              onChange={(e) => {
                setQuery(e.target.value);
                setLimit(PAGE);
              }}
            />
            <Segmented<HistoryFilter>
              value={filter}
              options={[
                ["all", t("pages.history.filterAll")],
                ["done", t("pages.history.filterDone")],
                ["failed", t("pages.history.filterFailed")],
              ]}
              onChange={(f) => {
                setFilter(f);
                setLimit(PAGE);
              }}
            />
          </div>

          {blocks.length === 0 ? (
            <p className={styles.muted}>{t("pages.history.nothingFound")}</p>
          ) : (
            <Days blocks={shown} lang={i18n.language} actions={actions} />
          )}

          {blocks.length > shown.length && (
            <button type="button" className={styles.more} onClick={() => setLimit((n) => n + PAGE)}>
              {t("pages.history.showMore", { count: blocks.length - shown.length })}
            </button>
          )}
        </>
      )}
    </div>
  );
}

/** Строки, разбитые по дням: «Сегодня», «Вчера», «8 декабря». */
function Days({
  blocks,
  lang,
  actions,
}: {
  blocks: HistoryBlock[];
  lang: string;
  actions: Actions;
}) {
  const { t } = useTranslation();
  const days: { key: string; at: number; blocks: HistoryBlock[] }[] = [];
  for (const block of blocks) {
    const key = dayKey(block.finishedAt);
    const last = days.at(-1);
    if (last?.key === key) last.blocks.push(block);
    else days.push({ key, at: block.finishedAt, blocks: [block] });
  }

  const label = (at: number) => {
    const ago = daysAgo(at);
    if (ago === 0) return t("pages.history.today");
    if (ago === 1) return t("pages.history.yesterday");
    const date = new Date(at * 1000);
    const thisYear = date.getFullYear() === new Date().getFullYear();
    return new Intl.DateTimeFormat(lang, {
      day: "numeric",
      month: "long",
      year: thisYear ? undefined : "numeric",
    }).format(date);
  };

  return (
    <div className={styles.days}>
      {days.map((day) => (
        <section key={day.key}>
          <h2 className={styles.day}>{label(day.at)}</h2>
          <ul className={styles.list}>
            {day.blocks.map((block) =>
              block.group ? (
                <GroupRow key={block.key} block={block} actions={actions} />
              ) : (
                <EntryRow key={block.key} entry={block.entries[0]!} actions={actions} />
              ),
            )}
          </ul>
        </section>
      ))}
    </div>
  );
}

function useTime() {
  const { i18n } = useTranslation();
  return (unixSeconds: number) =>
    new Intl.DateTimeFormat(i18n.language, { timeStyle: "short" }).format(unixSeconds * 1000);
}

/** Плейлист: итог и кнопки на всё сразу; раскрывается в список видео. */
function GroupRow({ block, actions }: { block: HistoryBlock; actions: Actions }) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const time = useTime();
  const [open, setOpen] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { entries } = block;
  const title = block.group?.title ?? "";
  const done = entries.filter((e) => e.status === "done").length;
  const failed = entries.length - done;
  const missing = entries.filter((e) => e.fileMissing).length;
  const retryable = entries.filter((e) => canRetry(e) && !actions.pending.has(e.id));
  const ids = entries.map((e) => e.id);

  const act = (action: () => Promise<void>) => {
    setError(null);
    action().catch((e: unknown) => setError(errorText(e)));
  };

  // Красным — только ошибки, остальное приглушённым.
  const summary: [string, string | undefined][] = [
    [t("pages.history.groupDone", { count: done, total: entries.length }), undefined],
  ];
  if (failed > 0) summary.push([t("pages.history.groupFailed", { count: failed }), styles.bad]);
  if (missing > 0) summary.push([t("pages.history.groupMissing", { count: missing }), styles.warn]);
  summary.push([time(block.finishedAt), undefined]);

  return (
    <li className={styles.group}>
      <div className={styles.groupHead}>
        <button
          type="button"
          className={styles.groupToggle}
          aria-expanded={open}
          onClick={() => setOpen((v) => !v)}
        >
          {open ? <ChevronDown size={18} /> : <ChevronRight size={18} />}
          <ListVideo size={18} />
          <span className={styles.groupText}>
            <span className={styles.groupTitle} title={title}>
              {t("pages.history.group", { title })}
            </span>
            <span className={styles.groupSummary}>
              {summary.map(([text, tone], i) => (
                <span key={i} className={tone}>
                  {i > 0 && " · "}
                  {text}
                </span>
              ))}
            </span>
          </span>
        </button>
        <div className={styles.actions}>
          {retryable.length > 0 && (
            <button
              type="button"
              onClick={() => act(() => actions.retry(retryable.map((e) => e.id)))}
            >
              <RotateCcw size={16} />
              {t("pages.history.retryGroup", { count: retryable.length })}
            </button>
          )}
          <IconButton
            label={t("pages.history.removeGroup")}
            onClick={() => act(() => actions.remove(ids))}
          >
            <Trash2 size={18} />
          </IconButton>
        </div>
      </div>
      {error && <p className={`${styles.line} ${styles.bad} ${styles.groupError}`}>{error}</p>}
      {open && (
        <ul className={styles.groupList}>
          {entries.map((entry) => (
            <EntryRow key={entry.id} entry={entry} actions={actions} />
          ))}
        </ul>
      )}
    </li>
  );
}

/** Одна загрузка: превью, итог, время и папка, действия. */
function EntryRow({ entry, actions }: { entry: HistoryEntry; actions: Actions }) {
  const { t, i18n } = useTranslation();
  const errorText = useErrorText();
  const downloadText = useDownloadErrorText();
  const time = useTime();
  const [error, setError] = useState<string | null>(null);
  const [details, setDetails] = useState(false);
  const { request } = entry;
  const lang = i18n.language;
  const title = request.title ?? request.url;
  const done = entry.status === "done";
  const pending = actions.pending.has(entry.id);
  const folder = entry.outputPath ? dirName(entry.outputPath) : request.outputDir;

  const act = (action: () => Promise<void>) => {
    setError(null);
    action().catch((e: unknown) => setError(errorText(e)));
  };

  let line: string;
  let icon: ReactNode;
  let tone: string | undefined;
  if (pending) {
    line = t("pages.history.requeued");
    icon = <Clock size={14} />;
    tone = styles.muted;
  } else if (done && entry.fileMissing) {
    line = t("pages.history.fileMissing");
    icon = <FileQuestion size={14} />;
    tone = styles.warn;
  } else if (done) {
    line = [
      entry.size !== null ? formatBytes(entry.size, lang) : null,
      entry.outputPath ? baseName(entry.outputPath) : null,
    ]
      .filter(Boolean)
      .join(" · ");
    icon = <CircleCheck size={14} />;
    tone = styles.ok;
  } else {
    line = entry.error ? downloadText(entry.error.kind) : t("jobs.status.failed");
    icon = <CircleAlert size={14} />;
    tone = styles.bad;
  }

  const Icon = request.merge ? ListVideo : request.options.mode === "audioOnly" ? Music : FileVideo;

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
          {icon}
          <span title={line}>{line}</span>
          {!done && !pending && entry.error && (
            <button
              type="button"
              className={styles.linkButton}
              onClick={() => setDetails((v) => !v)}
            >
              {details ? t("jobs.hideDetails") : t("jobs.details")}
            </button>
          )}
        </div>
        <div className={`${styles.line} ${styles.muted}`}>
          <span title={folder ?? undefined}>
            {[time(entry.finishedAt), folder].filter(Boolean).join(" · ")}
          </span>
        </div>
        {details && entry.error && <pre className={styles.details}>{entry.error.message}</pre>}
        {entry.skipped.length > 0 && (
          <div className={`${styles.line} ${styles.warn}`}>
            <CircleAlert size={14} />
            <span>{t("jobs.skippedParts", { count: entry.skipped.length })}</span>
          </div>
        )}
        {error && <div className={`${styles.line} ${styles.bad}`}>{error}</div>}
      </div>

      <div className={styles.actions}>
        {done && !entry.fileMissing && (
          <IconButton label={t("jobs.open")} onClick={() => act(() => api.historyOpen(entry.id))}>
            <Play size={18} />
          </IconButton>
        )}
        {done && (
          <IconButton
            label={entry.fileMissing ? t("pages.history.openFolder") : t("jobs.reveal")}
            onClick={() => act(() => api.historyReveal(entry.id))}
          >
            <FolderOpen size={18} />
          </IconButton>
        )}
        {canRetry(entry) && !pending && (
          <IconButton
            label={done ? t("pages.history.downloadAgain") : t("jobs.retry")}
            onClick={() => act(() => actions.retry([entry.id]))}
          >
            <RotateCcw size={18} />
          </IconButton>
        )}
        <IconButton
          label={t("pages.history.remove")}
          onClick={() => act(() => actions.remove([entry.id]))}
        >
          <Trash2 size={18} />
        </IconButton>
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
