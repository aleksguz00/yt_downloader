import { open } from "@tauri-apps/plugin-dialog";
import type {
  AudioFormat,
  CodecPreference,
  Container,
  DownloadMode,
  DownloadRequest,
  FormatOptions,
} from "@ytd/shared";
import {
  CircleAlert,
  Download,
  Film,
  FolderOpen,
  ListVideo,
  LoaderCircle,
  RefreshCw,
  RotateCcw,
  X,
} from "lucide-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

import { Segmented } from "../components/Segmented";
import { isErrorPayload } from "../lib/api";
import { estimateSize } from "../lib/estimate";
import { formatBytes, formatDuration } from "../lib/format";
import {
  AUDIO_FORMAT_LABEL,
  AUDIO_FORMATS,
  CODECS,
  CONTAINERS,
  QUALITY_OPTIONS,
} from "../lib/options";
import { useErrorText } from "../lib/useErrorText";
import { type BatchItem, itemMode, useBatch } from "../state/batch-context";
import { useJobs } from "../state/jobs-context";
import { usePlaylist } from "../state/playlist-context";
import { useSettings } from "../state/settings-context";
import styles from "./BatchView.module.css";

/** Список ссылок (этап 4): общие настройки, элементы, «Скачать всё». */
export function BatchView() {
  const { t, i18n } = useTranslation();
  const lang = i18n.language;
  const navigate = useNavigate();
  const batch = useBatch();
  const jobs = useJobs();
  const errorText = useErrorText();
  const { settings, appInfo } = useSettings();
  const [adding, setAdding] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const { items, options } = batch;
  const defaultDir = settings.downloads.defaultDir ?? appInfo.systemDownloadsDir;
  const commonDir = batch.dir ?? defaultDir;

  const modes = items.map((i) => itemMode(i, options));
  const anyVideo = modes.some((m) => m !== "audioOnly");
  const anyAudio = modes.some((m) => m === "audioOnly");

  const failed = items.filter((i) => i.probe.state === "error");
  // Плейлисты качаются со своей страницы (BATCH-6) — «Скачать всё» их не трогает.
  const playlists = items.filter((i) => i.probe.state === "playlist");
  const targets = items.filter((i) => i.probe.state !== "error" && i.probe.state !== "playlist");

  // Одно и то же видео по ссылкам, которые не удалось распознать как повтор заранее
  // (например, короткая ссылка другого сервиса), — подсвечиваем после получения сведений.
  const firstById = new Map<string, number>();
  const repeats = new Set<number>();
  for (const item of items) {
    if (item.probe.state !== "ready") continue;
    const first = firstById.get(item.probe.info.id);
    if (first === undefined) firstById.set(item.probe.info.id, item.id);
    else repeats.add(item.id);
  }

  let total = 0;
  let unknown = 0;
  for (const item of targets) {
    const size =
      item.probe.state === "ready"
        ? estimateSize(item.probe.info, { ...options, mode: itemMode(item, options) })
        : null;
    if (size === null) unknown++;
    else total += size;
  }

  const chooseDir = async (current: string): Promise<string | null> => {
    const picked = await open({
      directory: true,
      multiple: false,
      title: t("pages.links.chooseDirTitle"),
      defaultPath: current,
    });
    return typeof picked === "string" ? picked : null;
  };

  const requestFor = (item: BatchItem): DownloadRequest => {
    const info = item.probe.state === "ready" ? item.probe.info : null;
    return {
      url: info?.url ?? item.url,
      // Сведения ещё не пришли — очередь узнает название сама перед скачиванием.
      title: info?.title ?? null,
      thumbnail: info?.thumbnail ?? null,
      duration: info?.duration ?? null,
      options: { ...options, mode: itemMode(item, options) },
      outputDir: item.dir ?? batch.dir,
      fileName: item.name.trim() || null,
    };
  };

  const downloadAll = async () => {
    setError(null);
    setMessage(null);
    setAdding(true);
    const queued: number[] = [];
    let failure: unknown = null;
    // По одной и по порядку: очередь сохраняет порядок списка.
    for (const item of targets) {
      try {
        await jobs.add(requestFor(item));
        queued.push(item.id);
      } catch (e) {
        failure = e;
        break;
      }
    }
    batch.remove(queued);
    setAdding(false);
    if (failure !== null) {
      setError(errorText(failure));
    } else if (failed.length === 0 && playlists.length === 0) {
      void navigate("/queue");
    } else {
      setMessage(
        t("pages.links.batch.partlyQueued", {
          queued: queued.length,
          left: failed.length + playlists.length,
        }),
      );
    }
  };

  const summary = [
    t(`format.mode.${options.mode}`),
    options.mode === "audioOnly"
      ? AUDIO_FORMAT_LABEL[options.audioFormat]
      : [
          options.maxHeight === null
            ? t("settings.qualityBest")
            : t("pages.links.batch.upTo", { height: options.maxHeight }),
          options.container.toUpperCase(),
        ].join(" · "),
    folderName(commonDir),
  ].join(" · ");

  return (
    <div className={styles.batch}>
      {/* Свёрнуто: в узком окне развёрнутые настройки заняли бы весь экран, а сводка видна и так. */}
      <details className={styles.card}>
        <summary className={styles.summary}>
          <span className={styles.summaryTitle}>{t("pages.links.batch.common")}</span>
          <span className={styles.summaryText}>{summary}</span>
        </summary>

        <Row label={t("pages.links.mode")}>
          <Segmented<DownloadMode>
            value={options.mode}
            options={[
              ["videoAudio", t("format.mode.videoAudio")],
              ["audioOnly", t("format.mode.audioOnly")],
              ["videoOnly", t("format.mode.videoOnly")],
            ]}
            onChange={(mode) => batch.setOptions({ mode })}
          />
        </Row>

        {anyVideo && (
          <Row label={t("pages.links.quality")} hint={t("settings.qualityHint")}>
            <select
              value={options.maxHeight ?? "best"}
              onChange={(e) =>
                batch.setOptions({
                  maxHeight: e.target.value === "best" ? null : Number(e.target.value),
                })
              }
            >
              {QUALITY_OPTIONS.map((h) => (
                <option key={h ?? "best"} value={h ?? "best"}>
                  {h === null
                    ? t("settings.qualityBest")
                    : t("pages.links.batch.upTo", { height: h })}
                </option>
              ))}
            </select>
          </Row>
        )}

        {anyVideo && (
          <Row label={t("settings.container")}>
            <select
              value={options.container}
              onChange={(e) => batch.setOptions({ container: e.target.value as Container })}
            >
              {CONTAINERS.map((c) => (
                <option key={c} value={c}>
                  {c.toUpperCase()}
                </option>
              ))}
            </select>
          </Row>
        )}

        {anyAudio && (
          <Row label={t("settings.audioFormat")}>
            <select
              value={options.audioFormat}
              onChange={(e) => batch.setOptions({ audioFormat: e.target.value as AudioFormat })}
            >
              {AUDIO_FORMATS.map((f) => (
                <option key={f} value={f}>
                  {AUDIO_FORMAT_LABEL[f]}
                </option>
              ))}
            </select>
          </Row>
        )}

        {anyVideo && (
          <Row label={t("pages.links.codec")} hint={t(`format.codecHint.${options.codec}`)}>
            <select
              value={options.codec}
              onChange={(e) => batch.setOptions({ codec: e.target.value as CodecPreference })}
            >
              {CODECS.map((c) => (
                <option
                  key={c}
                  value={c}
                  disabled={c === "compatibility" && options.container === "webm"}
                >
                  {t(`format.codec.${c}`)}
                </option>
              ))}
            </select>
          </Row>
        )}

        <Row label={t("pages.links.folder")} hint={t("pages.links.batch.folderHint")}>
          <div className={styles.inline}>
            <code className={styles.path} title={commonDir}>
              {commonDir}
            </code>
            <button
              type="button"
              onClick={() => void chooseDir(commonDir).then((d) => d !== null && batch.setDir(d))}
            >
              <FolderOpen size={16} /> {t("pages.links.changeDir")}
            </button>
            {batch.dir !== null && (
              <button type="button" onClick={() => batch.setDir(null)}>
                <RotateCcw size={16} /> {t("pages.links.resetDir")}
              </button>
            )}
          </div>
        </Row>
      </details>

      <div className={styles.listHeader}>
        <span>{t("pages.links.batch.count", { count: items.length })}</span>
        {failed.length > 1 && (
          <button type="button" onClick={() => batch.retry(failed.map((i) => i.id))}>
            <RefreshCw size={16} /> {t("pages.links.batch.retryFailed", { count: failed.length })}
          </button>
        )}
      </div>

      <ul className={styles.list}>
        {items.map((item) => (
          <ItemRow
            key={item.id}
            item={item}
            options={options}
            commonDir={commonDir}
            repeat={repeats.has(item.id)}
            chooseDir={chooseDir}
          />
        ))}
      </ul>

      <div className={styles.footer}>
        <div className={styles.footerInfo}>
          {message && <span className={styles.message}>{message}</span>}
          {error && <span className={styles.formError}>{error}</span>}
          {!message && !error && (
            <span className={styles.size}>
              {total > 0
                ? t(unknown > 0 ? "pages.links.batch.sizePartial" : "pages.links.size", {
                    size: formatBytes(total, lang),
                  })
                : t("pages.links.sizeUnknown")}
            </span>
          )}
        </div>
        <button type="button" onClick={batch.clear} disabled={adding}>
          {t("pages.links.batch.clear")}
        </button>
        <button
          type="button"
          data-variant="primary"
          disabled={adding || targets.length === 0}
          onClick={() => void downloadAll()}
        >
          <Download size={16} /> {t("pages.links.batch.downloadAll", { count: targets.length })}
        </button>
      </div>
    </div>
  );
}

function ItemRow({
  item,
  options,
  commonDir,
  repeat,
  chooseDir,
}: {
  item: BatchItem;
  options: FormatOptions;
  commonDir: string;
  repeat: boolean;
  chooseDir: (current: string) => Promise<string | null>;
}) {
  const { t, i18n } = useTranslation();
  const batch = useBatch();
  const playlist = usePlaylist();
  const errorText = useErrorText();
  const { probe } = item;
  const info = probe.state === "ready" ? probe.info : null;
  const list = probe.state === "playlist" ? probe.info : null;
  const thumbnail = info?.thumbnail ?? list?.thumbnail;
  const title = info?.title ?? list?.title ?? item.url;
  // Режим, имя и папка — только у видео: плейлист настраивается на своей странице.
  const isVideo = probe.state !== "error" && probe.state !== "playlist";
  const mode = itemMode(item, options);
  const ext = mode === "audioOnly" ? options.audioFormat : options.container;

  let status: ReactNode;
  switch (probe.state) {
    case "waiting":
      status = <span className={styles.muted}>{t("pages.links.batch.waiting")}</span>;
      break;
    case "loading":
      status = (
        <span className={styles.muted}>
          <LoaderCircle size={14} className={styles.spin} /> {t("pages.links.batch.loading")}
        </span>
      );
      break;
    case "error":
      status = (
        <div className={styles.itemError}>
          <span>
            <CircleAlert size={14} /> {errorText(probe.error)}
          </span>
          {isErrorPayload(probe.error) && (
            <details>
              <summary>{t("errors.details")}</summary>
              <pre>{probe.error.message}</pre>
            </details>
          )}
        </div>
      );
      break;
    case "playlist":
      status = (
        <div className={styles.playlistRow}>
          <span className={styles.muted}>
            {t("pages.links.batch.playlist", { count: probe.info.entries.length })}
          </span>
          <button
            type="button"
            onClick={() =>
              playlist.open(
                probe.info,
                { kind: "batch", itemId: item.id },
                { options, dir: batch.dir },
              )
            }
          >
            <ListVideo size={16} /> {t("pages.links.batch.openPlaylist")}
          </button>
        </div>
      );
      break;
    case "ready": {
      const size = estimateSize(probe.info, { ...options, mode });
      const parts = [
        probe.info.channel,
        size !== null ? `≈ ${formatBytes(size, i18n.language)}` : null,
      ].filter(Boolean);
      status = <span className={styles.muted}>{parts.join(" · ")}</span>;
      break;
    }
  }

  return (
    <li className={styles.item} data-error={probe.state === "error" || undefined}>
      <div className={styles.thumb}>
        {thumbnail ? <img src={thumbnail} alt="" /> : <Film size={22} />}
        {info?.duration != null && (
          <span className={styles.duration}>{formatDuration(info.duration)}</span>
        )}
      </div>

      <div className={styles.body}>
        <div className={styles.titleRow}>
          <span className={styles.title} title={title}>
            {title}
          </span>
          {repeat && (
            <span className={styles.repeat} title={t("pages.links.batch.repeatHint")}>
              {t("pages.links.batch.repeat")}
            </span>
          )}
          {probe.state === "error" && (
            <button
              type="button"
              data-variant="icon"
              title={t("pages.links.batch.retry")}
              onClick={() => batch.retry([item.id])}
            >
              <RefreshCw size={16} />
            </button>
          )}
          <button
            type="button"
            data-variant="icon"
            title={t("pages.links.batch.remove")}
            onClick={() => batch.remove([item.id])}
          >
            <X size={18} />
          </button>
        </div>

        {status}

        {isVideo && (
          <div className={styles.controls}>
            <select
              className={styles.modeSelect}
              value={mode}
              title={t("pages.links.mode")}
              onChange={(e) => {
                const value = e.target.value as DownloadMode;
                batch.update(item.id, { mode: value === options.mode ? null : value });
              }}
            >
              <option value="videoAudio">{t("format.mode.videoAudio")}</option>
              <option value="audioOnly">{t("format.mode.audioOnly")}</option>
              <option value="videoOnly">{t("format.mode.videoOnly")}</option>
            </select>
            <div className={styles.name}>
              <input
                type="text"
                value={item.name}
                placeholder={info?.title ?? t("pages.links.batch.namePlaceholder")}
                title={t("pages.links.fileName")}
                onChange={(e) => batch.update(item.id, { name: e.target.value })}
                spellCheck={false}
              />
              <span className={styles.ext}>.{ext}</span>
            </div>
            <button
              type="button"
              data-variant="icon"
              data-active={item.dir !== null || undefined}
              title={t("pages.links.batch.itemDir")}
              onClick={() =>
                void chooseDir(item.dir ?? commonDir).then(
                  (d) => d !== null && batch.update(item.id, { dir: d }),
                )
              }
            >
              <FolderOpen size={18} />
            </button>
          </div>
        )}

        {item.dir !== null && isVideo && (
          <div className={styles.itemDir}>
            <code className={styles.path} title={item.dir}>
              {item.dir}
            </code>
            <button
              type="button"
              data-variant="icon"
              title={t("pages.links.batch.itemDirReset")}
              onClick={() => batch.update(item.id, { dir: null })}
            >
              <RotateCcw size={16} />
            </button>
          </div>
        )}
      </div>
    </li>
  );
}

/** Последняя часть пути — для краткой сводки. */
function folderName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

function Row({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className={styles.row}>
      <div className={styles.label}>
        <span>{label}</span>
        {hint && <small>{hint}</small>}
      </div>
      <div className={styles.control}>{children}</div>
    </div>
  );
}
