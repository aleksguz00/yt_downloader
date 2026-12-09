import { open } from "@tauri-apps/plugin-dialog";
import type {
  AudioFormat,
  CodecPreference,
  Container,
  DownloadMode,
  FormatOptions,
  VideoInfo,
} from "@ytd/shared";
import { CircleAlert, Download, FolderOpen, LoaderCircle, Package, RotateCcw } from "lucide-react";
import { type ClipboardEvent, type FormEvent, type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";

import { PageHeader } from "../components/PageHeader";
import { Segmented } from "../components/Segmented";
import { isErrorPayload } from "../lib/api";
import { availableHeights, estimateSize } from "../lib/estimate";
import { formatBytes, formatCount, formatDate, formatDuration } from "../lib/format";
import { AUDIO_FORMATS, CODECS, CONTAINERS, AUDIO_FORMAT_LABEL } from "../lib/options";
import { useErrorText } from "../lib/useErrorText";
import { useDeps } from "../state/deps-context";
import { useJobs } from "../state/jobs-context";
import { useLinks } from "../state/links-context";
import { useSettings } from "../state/settings-context";
import styles from "./LinksPage.module.css";

function looksLikeUrl(text: string): boolean {
  return /^https?:\/\/\S+$/i.test(text) || /^(www\.)?(youtube\.com|youtu\.be)\/\S+$/i.test(text);
}

/** Скачивание по одной ссылке (этап 3): предпросмотр, выбор формата, папки и имени. */
export function LinksPage() {
  const { t } = useTranslation();
  const { overview } = useDeps();
  const errorText = useErrorText();
  const { draft, setUrl, show } = useLinks();
  const { url, probe } = draft;

  const toolsMissing =
    overview?.tools.some((s) => (s.tool === "ytDlp" || s.tool === "ffmpeg") && !s.installed) ??
    false;

  const onSubmit = (e: FormEvent) => {
    e.preventDefault();
    show(url);
  };

  // Вставили ссылку — сразу показываем видео, без нажатия кнопки.
  const onPaste = (e: ClipboardEvent<HTMLInputElement>) => {
    const text = e.clipboardData.getData("text").trim();
    if (!looksLikeUrl(text)) return;
    e.preventDefault();
    show(text);
  };

  return (
    <div className={styles.page}>
      <PageHeader title={t("pages.links.title")} />

      <form className={styles.urlBar} onSubmit={onSubmit}>
        <input
          type="url"
          value={url}
          placeholder={t("pages.links.placeholder")}
          onChange={(e) => setUrl(e.target.value)}
          onPaste={onPaste}
          spellCheck={false}
          autoFocus
        />
        <button type="submit" disabled={!url.trim() || probe.state === "loading"}>
          {t("pages.links.show")}
        </button>
      </form>

      {toolsMissing && (
        <div className={styles.notice}>
          <Package size={18} />
          <span>{t("pages.links.needComponents")}</span>
          <Link to="/components" className={styles.noticeLink}>
            {t("pages.links.openComponents")}
          </Link>
        </div>
      )}

      {probe.state === "loading" && (
        <div className={styles.loading}>
          <LoaderCircle size={20} className={styles.spin} />
          {t("pages.links.loading")}
        </div>
      )}

      {probe.state === "error" && (
        <div className={styles.error} role="alert">
          <CircleAlert size={18} />
          <div>
            <div>{errorText(probe.error)}</div>
            {isErrorPayload(probe.error) && (
              <details>
                <summary>{t("errors.details")}</summary>
                <pre>{probe.error.message}</pre>
              </details>
            )}
          </div>
        </div>
      )}

      {probe.state === "ready" && <VideoForm info={probe.info} options={probe.options} />}
    </div>
  );
}

function VideoForm({ info, options }: { info: VideoInfo; options: FormatOptions }) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language;
  const navigate = useNavigate();
  const { settings, appInfo } = useSettings();
  const jobs = useJobs();
  const links = useLinks();
  const { dir, name } = links.draft;
  const { setDir, setName } = links;
  const errorText = useErrorText();
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const set = links.setOptions;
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

  // Задача ушла в очередь — страница очищается для следующей ссылки, показываем загрузку.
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
      .then(() => {
        links.reset();
        void navigate("/queue");
      })
      .catch((e: unknown) => {
        setAdding(false);
        setError(errorText(e));
      });
  };

  const meta = [
    info.channel,
    info.viewCount !== null
      ? t("pages.links.views", { count: formatCount(info.viewCount, lang) })
      : null,
    info.uploadDate ? formatDate(info.uploadDate, lang) : null,
  ].filter(Boolean);

  return (
    <>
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
          <button type="button" data-variant="primary" disabled={adding} onClick={download}>
            <Download size={16} /> {t("pages.links.download")}
          </button>
        </div>
        {error && <p className={styles.formError}>{error}</p>}
      </section>
    </>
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
