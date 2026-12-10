import type { FeedChannel, FeedItem, FeedPlaylist, FeedVideo } from "@ytd/shared";
import {
  Check,
  CircleUser,
  Download,
  Film,
  ListChecks,
  ListPlus,
  ListVideo,
  LoaderCircle,
  SlidersHorizontal,
} from "lucide-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { ErrorBox } from "../components/ErrorBox";
import { type Feed, itemKey } from "../lib/feed";
import { formatAgo, formatCount, formatDuration } from "../lib/format";
import { linkKey } from "../lib/links";
import { defaultOptions } from "../lib/options";
import { useErrorText } from "../lib/useErrorText";
import { useBatch } from "../state/batch-context";
import { isActive, useJobs } from "../state/jobs-context";
import { useBrowse } from "../state/browse-context";
import { useSettings } from "../state/settings-context";
import styles from "./FeedGrid.module.css";

/** Ключи коротких подписей «почему не скачать» — те же, что у видео плейлиста. */
const PROBLEM_KEY = {
  unavailable: "unavailable",
  live: "live",
  loginRequired: "loginRequired",
  ageRestricted: "loginRequired",
  playlist: "playlist",
} as const;

type Mark = "active" | "done";

/** Видео уже в очереди или скачано — по ключу ссылки (`linkKey`). */
function useQueueMarks(): Map<string, Mark> {
  const { jobs } = useJobs();
  return useMemo(() => {
    const marks = new Map<string, Mark>();
    for (const job of jobs) {
      const key = linkKey(job.request.url);
      if (isActive(job.status)) marks.set(key, "active");
      else if ((job.status === "done" || job.status === "skipped") && !marks.has(key)) {
        marks.set(key, "done");
      }
    }
    return marks;
  }, [jobs]);
}

/**
 * Лента карточек (SRCH-1) с подгрузкой следующей страницы (SRCH-2): выдача поиска,
 * вкладка канала или раздел аккаунта. `viewId` — чья лента: `null` — верхнего уровня.
 */
export function FeedBody({
  feed,
  viewId,
  inChannel = false,
  emptyText,
}: {
  feed: Feed;
  viewId: number | null;
  /** На странице канала имя канала в карточках не нужно. */
  inChannel?: boolean;
  /** Что написать, если лента пустая. */
  emptyText: string;
}) {
  const { t } = useTranslation();
  const browse = useBrowse();
  const batch = useBatch();
  const marks = useQueueMarks();
  const listed = useMemo(() => new Set(batch.items.map((i) => i.key)), [batch.items]);

  if (feed.status === "loading") return <Skeleton />;
  if (feed.status === "error") {
    return <ErrorBox error={feed.error} onRetry={() => browse.retry(viewId)} />;
  }
  if (feed.items.length === 0) {
    return <p className={styles.empty}>{emptyText}</p>;
  }

  return (
    <>
      <div className={styles.grid}>
        {feed.items.map((item) => (
          <Card
            key={itemKey(item)}
            item={item}
            mark={marks.get(linkKey(item.url))}
            listed={listed.has(linkKey(item.url))}
            inChannel={inChannel}
          />
        ))}
      </div>
      <div className={styles.footer}>
        {feed.more === "loading" ? (
          <span className={styles.loading}>
            <LoaderCircle size={18} className={styles.spin} /> {t("pages.search.loadingMore")}
          </span>
        ) : feed.more === "error" ? (
          <ErrorBox error={feed.error} onRetry={() => browse.loadMore(viewId)} />
        ) : feed.hasMore ? (
          <button type="button" onClick={() => browse.loadMore(viewId)}>
            {t("pages.search.more")}
          </button>
        ) : (
          <span className={styles.end}>{t("pages.search.end")}</span>
        )}
      </div>
    </>
  );
}

function Card(props: { item: FeedItem; mark?: Mark; listed: boolean; inChannel: boolean }) {
  const { item } = props;
  switch (item.kind) {
    case "video":
      return <VideoCard {...props} video={item} />;
    case "playlist":
      return <PlaylistCard {...props} playlist={item} />;
    case "channel":
      return <ChannelCard channel={item} />;
  }
}

/** Пока грузится первая страница — серые заготовки карточек. */
function Skeleton() {
  return (
    <div className={styles.grid} aria-busy="true">
      {Array.from({ length: 8 }, (_, i) => (
        <div key={i} className={styles.skeleton}>
          <div className={styles.skeletonThumb} />
          <div className={styles.skeletonLine} />
          <div className={styles.skeletonLine} />
        </div>
      ))}
    </div>
  );
}

/** Имя автора: на странице канала — просто текст, иначе — открывает канал (SRCH-5). */
function ChannelName({
  name,
  url,
  inChannel,
}: {
  name: string | null;
  url: string | null;
  inChannel: boolean;
}) {
  const browse = useBrowse();
  if (!name || inChannel) return null;
  if (!url) return <span className={styles.channel}>{name}</span>;
  return (
    <button
      type="button"
      className={styles.channelLink}
      onClick={() => browse.openChannel({ url, title: name, avatar: null })}
    >
      {name}
    </button>
  );
}

/** «В список» (BATCH): ссылка уходит в список на странице «Ссылки». */
function ToListButton({ url, listed }: { url: string; listed: boolean }) {
  const { t } = useTranslation();
  const batch = useBatch();
  return (
    <button
      type="button"
      data-variant="icon"
      title={listed ? t("pages.search.inList") : t("pages.search.toList")}
      aria-label={listed ? t("pages.search.inList") : t("pages.search.toList")}
      disabled={listed}
      onClick={() => batch.add([url])}
    >
      {listed ? <ListChecks size={18} /> : <ListPlus size={18} />}
    </button>
  );
}

function VideoCard({
  video,
  mark,
  listed,
  inChannel,
}: {
  video: FeedVideo;
  mark?: Mark;
  listed: boolean;
  inChannel: boolean;
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language;
  const browse = useBrowse();
  const jobs = useJobs();
  const { settings } = useSettings();
  const errorText = useErrorText();
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const openForm = () =>
    browse.openVideo({ url: video.url, title: video.title, thumbnail: video.thumbnail });

  // «Скачать» — сразу в очередь с настройками по умолчанию (SRCH-4). Качество «не выше»
  // yt-dlp подберёт сам из доступных у этого видео.
  const download = () => {
    setError(null);
    setAdding(true);
    jobs
      .add({
        url: video.url,
        title: video.title,
        thumbnail: video.thumbnail,
        duration: video.duration,
        options: defaultOptions(settings.downloads),
        outputDir: null,
        fileName: null,
      })
      .catch((e: unknown) => setError(errorText(e)))
      .finally(() => setAdding(false));
  };

  const meta = [
    video.viewCount !== null
      ? t("pages.search.views", { count: formatCount(video.viewCount, lang) })
      : null,
    video.approxTimestamp !== null ? formatAgo(video.approxTimestamp, lang) : null,
  ].filter(Boolean);

  return (
    <article className={styles.card}>
      <button
        type="button"
        className={styles.thumb}
        title={t("pages.search.configureHint")}
        onClick={openForm}
      >
        {video.thumbnail ? (
          <img src={video.thumbnail} alt="" loading="lazy" decoding="async" />
        ) : (
          <Film size={28} />
        )}
        {video.duration !== null && (
          <span className={styles.duration}>{formatDuration(video.duration)}</span>
        )}
        {video.problem && (
          <span className={styles.problem} title={t(`downloadErrors.${video.problem}`)}>
            {t(
              `pages.playlist.problem.${video.problem in PROBLEM_KEY ? PROBLEM_KEY[video.problem as keyof typeof PROBLEM_KEY] : "unavailable"}`,
            )}
          </span>
        )}
        {mark && (
          <span className={styles.mark} data-mark={mark}>
            {mark === "done" ? <Check size={14} /> : <Download size={14} />}
            {t(`pages.search.mark.${mark}`)}
          </span>
        )}
      </button>
      <div className={styles.body}>
        <h3 className={styles.title} title={video.title}>
          <button type="button" onClick={openForm}>
            {video.title}
          </button>
        </h3>
        <ChannelName name={video.channel} url={video.channelUrl} inChannel={inChannel} />
        {meta.length > 0 && <p className={styles.meta}>{meta.join(" · ")}</p>}
      </div>
      <div className={styles.actions}>
        <button
          type="button"
          data-variant="primary"
          title={t("pages.search.downloadHint")}
          disabled={adding || video.problem !== null}
          onClick={download}
        >
          <Download size={16} /> {t("pages.search.download")}
        </button>
        <button
          type="button"
          data-variant="icon"
          title={t("pages.search.configureHint")}
          aria-label={t("pages.search.configure")}
          disabled={video.problem !== null}
          onClick={openForm}
        >
          <SlidersHorizontal size={18} />
        </button>
        <ToListButton url={video.url} listed={listed} />
      </div>
      {error && <p className={styles.error}>{error}</p>}
    </article>
  );
}

function PlaylistCard({
  playlist,
  listed,
  inChannel,
}: {
  playlist: FeedPlaylist;
  listed: boolean;
  inChannel: boolean;
}) {
  const { t } = useTranslation();
  const browse = useBrowse();
  const open = () => browse.openPlaylist({ url: playlist.url, title: playlist.title });
  return (
    <article className={styles.card}>
      <button type="button" className={styles.thumb} onClick={open}>
        {playlist.thumbnail ? (
          <img src={playlist.thumbnail} alt="" loading="lazy" decoding="async" />
        ) : (
          <ListVideo size={28} />
        )}
        <span className={styles.duration}>
          <ListVideo size={14} /> {t("pages.search.playlistBadge")}
        </span>
      </button>
      <div className={styles.body}>
        <h3 className={styles.title} title={playlist.title}>
          <button type="button" onClick={open}>
            {playlist.title}
          </button>
        </h3>
        <ChannelName name={playlist.channel} url={playlist.channelUrl} inChannel={inChannel} />
      </div>
      <div className={styles.actions}>
        <button type="button" data-variant="primary" onClick={open}>
          <ListVideo size={16} /> {t("pages.search.openPlaylist")}
        </button>
        <ToListButton url={playlist.url} listed={listed} />
      </div>
    </article>
  );
}

function ChannelCard({ channel }: { channel: FeedChannel }) {
  const { t, i18n } = useTranslation();
  const browse = useBrowse();
  const open = () =>
    browse.openChannel({ url: channel.url, title: channel.title, avatar: channel.thumbnail });
  const meta = [
    channel.handle,
    channel.subscribers !== null
      ? t("pages.search.subscribers", { count: formatCount(channel.subscribers, i18n.language) })
      : null,
  ].filter(Boolean);
  return (
    <article className={styles.card}>
      <button type="button" className={styles.avatarBox} onClick={open}>
        {channel.thumbnail ? (
          <img src={channel.thumbnail} alt="" loading="lazy" decoding="async" />
        ) : (
          <CircleUser size={48} strokeWidth={1.25} />
        )}
      </button>
      <div className={styles.body}>
        <h3 className={styles.title} title={channel.title}>
          <button type="button" onClick={open}>
            {channel.title}
          </button>
        </h3>
        {meta.length > 0 && <p className={styles.meta}>{meta.join(" · ")}</p>}
      </div>
      <div className={styles.actions}>
        <button type="button" data-variant="primary" onClick={open}>
          <CircleUser size={16} /> {t("pages.search.openChannel")}
        </button>
      </div>
    </article>
  );
}
