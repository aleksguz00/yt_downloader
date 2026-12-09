import { open } from "@tauri-apps/plugin-dialog";
import type {
  AudioFormat,
  CodecPreference,
  Container,
  DownloadMode,
  FormatOptions,
  VideoInfo,
} from "@ytd/shared";
import { Download, FolderOpen, ListPlus, ListVideo, RotateCcw } from "lucide-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

import { Segmented } from "../components/Segmented";
import { availableHeights, estimateSize } from "../lib/estimate";
import { formatBytes, formatCount, formatDate, formatDuration } from "../lib/format";
import { AUDIO_FORMAT_LABEL, AUDIO_FORMATS, CODECS, CONTAINERS } from "../lib/options";
import { useErrorText } from "../lib/useErrorText";
import { useBatch } from "../state/batch-context";
import { useJobs } from "../state/jobs-context";
import { useSettings } from "../state/settings-context";
import styles from "./VideoForm.module.css";

export interface VideoFormProps {
  info: VideoInfo;
  options: FormatOptions;
  /** Своя папка; `null` — по умолчанию. */
  dir: string | null;
  /** Своё имя файла; пусто — название видео. */
  name: string;
  setOptions: (patch: Partial<FormatOptions>) => void;
  setDir: (dir: string | null) => void;
  setName: (name: string) => void;
  /** Задача ушла в очередь. */
  onQueued: () => void;
  /** Видео перенесено в список ссылок. */
  onListed: () => void;
  /** Видео открыто из плейлиста — кнопка «Открыть весь плейлист». */
  onOpenPlaylist?: () => void;
}

/**
 * Одно видео перед скачиванием (DL-2…DL-8): режим, качество, формат, кодек, папка, имя.
 * Страница «Ссылки» и «Скачать…» в поиске.
 */
export function VideoForm({
  info,
  options,
  dir,
  name,
  setOptions: set,
  setDir,
  setName,
  onQueued,
  onListed,
  onOpenPlaylist,
}: VideoFormProps) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language;
  const { settings, appInfo } = useSettings();
  const jobs = useJobs();
  const batch = useBatch();
  const errorText = useErrorText();
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const heights = availableHeights(info);
  const audioOnly = options.mode === "audioOnly";
  const defaultDir = settings.downloads.defaultDir ?? appInfo.systemDownloadsDir;
  const size = estimateSize(info, options);
  const ext = audioOnly ? options.audioFormat : options.container;

  const sizeLabel = (maxHeight: number | null) => {
    const s = estimateSize(info, { ...options, maxHeight });
    return s === null ? "" : ` · ≈ ${formatBytes(s, lang)}`;
  };
  const fpsAt = (h: number) =>
    Math.max(0, ...info.videoFormats.filter((f) => f.height === h).map((f) => f.fps ?? 0));
  const heightLabel = (h: number) => `${h}p${fpsAt(h) > 30 ? Math.round(fpsAt(h)) : ""}`;

  const chooseDir = async () => {
    const picked = await open({
      directory: true,
      multiple: false,
      title: t("pages.links.chooseDirTitle"),
      defaultPath: dir ?? defaultDir,
    });
    if (typeof picked === "string") setDir(picked);
  };

  const download = () => {
    setError(null);
    setAdding(true);
    jobs
      .add({
        url: info.url,
        title: info.title,
        thumbnail: info.thumbnail,
        duration: info.duration,
        options,
        outputDir: dir,
        fileName: name.trim() || null,
      })
      .then(onQueued)
      .catch((e: unknown) => {
        setAdding(false);
        setError(errorText(e));
      });
  };

  // Это видео становится первым в списке, его настройки — общими для списка.
  const toList = () => {
    batch.addPreviewed(info, { options, dir, name });
    onListed();
  };

  const meta = [
    info.channel,
    info.viewCount !== null
      ? t("pages.links.views", { count: formatCount(info.viewCount, lang) })
      : null,
    info.uploadDate ? formatDate(info.uploadDate, lang) : null,
  ].filter(Boolean);

  return (
    <div className={styles.video}>
      <section className={styles.preview}>
        <div className={styles.thumb}>
          {info.thumbnail && <img src={info.thumbnail} alt="" />}
          {info.duration !== null && (
            <span className={styles.duration}>{formatDuration(info.duration)}</span>
          )}
        </div>
        <div className={styles.meta}>
          <h2>{info.title}</h2>
          <p>{meta.join(" · ")}</p>
          {onOpenPlaylist && (
            <button
              type="button"
              className={styles.openPlaylist}
              title={t("pages.playlist.openFullHint")}
              onClick={onOpenPlaylist}
            >
              <ListVideo size={16} /> {t("pages.playlist.openFull")}
            </button>
          )}
        </div>
      </section>

      <section className={styles.card}>
        <Row label={t("pages.links.mode")}>
          <Segmented<DownloadMode>
            value={options.mode}
            options={[
              ["videoAudio", t("format.mode.videoAudio")],
              ["audioOnly", t("format.mode.audioOnly")],
              ["videoOnly", t("format.mode.videoOnly")],
            ]}
            onChange={(mode) => set({ mode })}
          />
        </Row>

        {!audioOnly && heights.length > 0 && (
          <Row label={t("pages.links.quality")}>
            <select
              value={options.maxHeight ?? "best"}
              onChange={(e) =>
                set({ maxHeight: e.target.value === "best" ? null : Number(e.target.value) })
              }
            >
              <option value="best">
                {t("pages.links.qualityBest", { height: heightLabel(heights[0] ?? 0) })}
                {sizeLabel(null)}
              </option>
              {heights.map((h) => (
                <option key={h} value={h}>
                  {heightLabel(h)}
                  {sizeLabel(h)}
                </option>
              ))}
            </select>
          </Row>
        )}

        <Row label={t("pages.links.format")}>
          {audioOnly ? (
            <select
              value={options.audioFormat}
              onChange={(e) => set({ audioFormat: e.target.value as AudioFormat })}
            >
              {AUDIO_FORMATS.map((f) => (
                <option key={f} value={f}>
                  {AUDIO_FORMAT_LABEL[f]}
                </option>
              ))}
            </select>
          ) : (
            <select
              value={options.container}
              onChange={(e) => set({ container: e.target.value as Container })}
            >
              {CONTAINERS.map((c) => (
                <option key={c} value={c}>
                  {c.toUpperCase()}
                </option>
              ))}
            </select>
          )}
        </Row>

        {!audioOnly && (
          <Row label={t("pages.links.codec")} hint={t(`format.codecHint.${options.codec}`)}>
            <select
              value={options.codec}
              onChange={(e) => set({ codec: e.target.value as CodecPreference })}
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

        <Row label={t("pages.links.folder")}>
          <div className={styles.inline}>
            <code className={styles.path} title={dir ?? defaultDir}>
              {dir ?? defaultDir}
            </code>
            <button type="button" onClick={() => void chooseDir()}>
              <FolderOpen size={16} /> {t("pages.links.changeDir")}
            </button>
            {dir !== null && (
              <button type="button" onClick={() => setDir(null)}>
                <RotateCcw size={16} /> {t("pages.links.resetDir")}
              </button>
            )}
          </div>
        </Row>

        <Row label={t("pages.links.fileName")}>
          <div className={styles.inline}>
            <input
              type="text"
              className={styles.nameInput}
              value={name}
              placeholder={info.title}
              onChange={(e) => setName(e.target.value)}
              spellCheck={false}
            />
            <span className={styles.ext}>.{ext}</span>
          </div>
        </Row>

        <div className={styles.footer}>
          <span className={styles.size}>
            {size !== null
              ? t("pages.links.size", { size: formatBytes(size, lang) })
              : t("pages.links.sizeUnknown")}
          </span>
          <button
            type="button"
            disabled={adding}
            title={t("pages.links.toListHint")}
            onClick={toList}
          >
            <ListPlus size={16} /> {t("pages.links.toList")}
          </button>
          <button type="button" data-variant="primary" disabled={adding} onClick={download}>
            <Download size={16} /> {t("pages.links.download")}
          </button>
        </div>
        {error && <p className={styles.formError}>{error}</p>}
      </section>
    </div>
  );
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
