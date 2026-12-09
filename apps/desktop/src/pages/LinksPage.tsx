import { CircleAlert, Film, List, ListVideo, LoaderCircle, Package } from "lucide-react";
import { type ClipboardEvent, type FormEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";

import { PageHeader } from "../components/PageHeader";
import { isErrorPayload } from "../lib/api";
import { parseLinks, playlistUrlOf } from "../lib/links";
import { useErrorText } from "../lib/useErrorText";
import { useBatch } from "../state/batch-context";
import { useDeps } from "../state/deps-context";
import { useLinks } from "../state/links-context";
import { usePlaylist } from "../state/playlist-context";
import { BatchView } from "./BatchView";
import styles from "./LinksPage.module.css";
import { PlaylistView } from "./PlaylistView";
import { VideoForm } from "./VideoForm";

/** Что получилось при добавлении ссылок в список. */
type AddNotice = { added: number; duplicates: number } | "noLinks";

/**
 * Скачивание по ссылкам. Одна ссылка — подробная форма одного видео (этап 3);
 * несколько ссылок или «В список» — список (этап 4, BATCH-1…5);
 * ссылка на плейлист — его состав (этап 5, PL-1…8). Плейлист показывается поверх
 * остального: закрыли — снова видна форма или список.
 */
export function LinksPage() {
  const { t } = useTranslation();
  const playlist = usePlaylist();
  if (playlist.current) {
    return (
      <div className={styles.page}>
        <PageHeader title={t("pages.playlist.title")} />
        <PlaylistView playlist={playlist.current} />
      </div>
    );
  }
  return <LinksContent />;
}

function LinksContent() {
  const { t } = useTranslation();
  const { overview } = useDeps();
  const errorText = useErrorText();
  const links = useLinks();
  const batch = useBatch();
  const { draft, setUrl, show } = links;
  const { url, probe } = draft;
  const navigate = useNavigate();
  const listMode = batch.items.length > 0;
  // Видео открыто из плейлиста (`watch?v=…&list=…`) — можно открыть плейлист целиком.
  const playlistUrl = playlistUrlOf(draft.url);
  // Поле ввода в режиме списка — своё: туда вставляют следующие ссылки.
  const [listInput, setListInput] = useState("");
  const [notice, setNotice] = useState<AddNotice | null>(null);

  const toolsMissing =
    overview?.tools.some((s) => (s.tool === "ytDlp" || s.tool === "ffmpeg") && !s.installed) ??
    false;

  const submitText = (text: string) => {
    const { urls, duplicates } = parseLinks(text);
    if (!listMode && urls.length <= 1) {
      setNotice(null);
      // Не нашли ссылку — пусть yt-dlp сам скажет, что с ней не так.
      show(urls[0] ?? text);
      return;
    }
    if (urls.length === 0) {
      setNotice("noLinks");
      return;
    }
    const result = batch.add(urls);
    if (!listMode) links.reset();
    setListInput("");
    setNotice({ added: result.added, duplicates: duplicates + result.duplicates });
  };

  const onSubmit = (e: FormEvent) => {
    e.preventDefault();
    submitText(listMode ? listInput : url);
  };

  // Вставили ссылку (или список) — сразу показываем, без нажатия кнопки.
  // Текст берём из буфера целиком: однострочное поле само выкинуло бы переводы строк.
  const onPaste = (e: ClipboardEvent<HTMLInputElement>) => {
    const text = e.clipboardData.getData("text");
    if (parseLinks(text).urls.length === 0) return;
    e.preventDefault();
    submitText(text);
  };

  const value = listMode ? listInput : url;
  const busy = !listMode && probe.state === "loading";

  return (
    <div className={styles.page}>
      <PageHeader title={listMode ? t("pages.links.listTitle") : t("pages.links.title")} />

      <form className={styles.urlBar} onSubmit={onSubmit}>
        <input
          type="text"
          inputMode="url"
          value={value}
          placeholder={listMode ? t("pages.links.addPlaceholder") : t("pages.links.placeholder")}
          onChange={(e) => (listMode ? setListInput(e.target.value) : setUrl(e.target.value))}
          onPaste={onPaste}
          spellCheck={false}
          autoFocus
        />
        <button type="submit" disabled={!value.trim() || busy}>
          {listMode ? t("pages.links.add") : t("pages.links.show")}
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

      {listMode && notice !== null && (
        <p className={styles.addNotice}>
          {notice === "noLinks"
            ? t("pages.links.batch.noLinks")
            : [
                t("pages.links.batch.added", { count: notice.added }),
                notice.duplicates > 0
                  ? t("pages.links.batch.duplicates", { count: notice.duplicates })
                  : null,
              ]
                .filter(Boolean)
                .join(" · ")}
        </p>
      )}

      {listMode ? (
        <BatchView />
      ) : (
        <>
          {probe.state === "idle" && <Hints />}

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

          {probe.state === "ready" && (
            <VideoForm
              info={probe.info}
              options={probe.options}
              dir={draft.dir}
              name={draft.name}
              setOptions={links.setOptions}
              setDir={links.setDir}
              setName={links.setName}
              // Задача ушла в очередь — страница очищается для следующей ссылки, показываем загрузку.
              onQueued={() => {
                links.reset();
                void navigate("/queue");
              }}
              onListed={links.reset}
              onOpenPlaylist={playlistUrl ? () => show(playlistUrl) : undefined}
            />
          )}
        </>
      )}
    </div>
  );
}

/** Пустая страница: что сюда можно вставить (о плейлистах иначе не догадаться). */
function Hints() {
  const { t } = useTranslation();
  const items = [
    { icon: Film, text: t("pages.links.hints.video") },
    { icon: ListVideo, text: t("pages.links.hints.playlist") },
    { icon: List, text: t("pages.links.hints.several") },
  ];
  return (
    <section className={styles.hints}>
      <h2>{t("pages.links.hints.title")}</h2>
      <ul>
        {items.map(({ icon: Icon, text }) => (
          <li key={text}>
            <Icon size={18} />
            <span>{text}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}
