import type { ChannelTab } from "@ytd/shared";
import { ArrowLeft, CircleUser, ListChecks, LoaderCircle, Package } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { ErrorBox } from "../components/ErrorBox";
import { Segmented } from "../components/Segmented";
import { formatCount } from "../lib/format";
import { type BrowseView, useBrowse } from "../state/browse-context";
import { useDeps } from "../state/deps-context";
import { PlaylistContext } from "../state/playlist-context";
import styles from "./BrowseScreens.module.css";
import { FeedBody } from "./FeedGrid";
import { PlaylistView } from "./PlaylistView";
import { VideoForm } from "./VideoForm";

// Экраны поверх ленты карточек — общие у «Поиска» и «Аккаунта» (этапы 6–7).

/** Без yt-dlp ленты не работают. */
export function ToolsNotice({ text }: { text: string }) {
  const { t } = useTranslation();
  const { overview } = useDeps();
  const missing = overview?.tools.some((s) => s.tool === "ytDlp" && !s.installed) ?? false;
  if (!missing) return null;
  return (
    <div className={styles.notice}>
      <Package size={18} />
      <span>{text}</span>
      <Link to="/components" className={styles.noticeLink}>
        {t("pages.links.openComponents")}
      </Link>
    </div>
  );
}

export function ViewScreen({ view }: { view: BrowseView }) {
  switch (view.kind) {
    case "channel":
      return <ChannelScreen view={view} />;
    case "video":
      return <VideoScreen view={view} />;
    case "playlist":
      return <PlaylistScreen view={view} />;
  }
}

function BackButton() {
  const { t } = useTranslation();
  const browse = useBrowse();
  return (
    <button type="button" className={styles.back} onClick={browse.back}>
      <ArrowLeft size={18} /> {t("pages.search.back")}
    </button>
  );
}

export function Loading({ text, hint }: { text: string; hint?: string }) {
  return (
    <div className={styles.loading}>
      <LoaderCircle size={20} className={styles.spin} />
      <div>
        <div>{text}</div>
        {hint && <small>{hint}</small>}
      </div>
    </div>
  );
}

/** Канал (SRCH-5): шапка, вкладки «Видео» и «Плейлисты», все видео — списком для выбора. */
function ChannelScreen({ view }: { view: Extract<BrowseView, { kind: "channel" }> }) {
  const { t, i18n } = useTranslation();
  const browse = useBrowse();
  const feed = view.feeds[view.tab];
  const header = view.feeds.videos?.channel ?? view.feeds.playlists?.channel ?? null;
  const avatar = header?.avatar ?? view.avatar;
  const title = header?.title ?? view.title;
  const meta = [
    header?.handle,
    header && header.subscribers !== null
      ? t("pages.search.subscribers", { count: formatCount(header.subscribers, i18n.language) })
      : null,
  ].filter(Boolean);

  return (
    <>
      <BackButton />
      <header className={styles.channelHead}>
        <div className={styles.avatar}>
          {avatar ? <img src={avatar} alt="" /> : <CircleUser size={40} strokeWidth={1.25} />}
        </div>
        <div className={styles.channelText}>
          <h2 title={title}>{title}</h2>
          {meta.length > 0 && <p>{meta.join(" · ")}</p>}
        </div>
      </header>
      <div className={styles.toolbar}>
        <Segmented<ChannelTab>
          value={view.tab}
          options={[
            ["videos", t("pages.search.channel.videos")],
            ["playlists", t("pages.search.channel.playlists")],
          ]}
          onChange={(tab) => browse.setChannelTab(view.id, tab)}
        />
        {view.tab === "videos" && header && (
          <button
            type="button"
            title={t("pages.search.channel.pickHint")}
            onClick={() => browse.openPlaylist({ url: header.videosUrl, title: header.title })}
          >
            <ListChecks size={16} /> {t("pages.search.channel.pick")}
          </button>
        )}
      </div>
      {feed && (
        <FeedBody
          feed={feed}
          viewId={view.id}
          inChannel
          emptyText={t("pages.search.channel.empty")}
        />
      )}
    </>
  );
}

/** «Скачать…» (SRCH-4): та же форма, что на странице «Ссылки». */
function VideoScreen({ view }: { view: Extract<BrowseView, { kind: "video" }> }) {
  const { t } = useTranslation();
  const browse = useBrowse();
  const { probe } = view;
  return (
    <>
      <BackButton />
      {probe.state === "loading" && (
        <div className={styles.pending}>
          {view.thumbnail && <img src={view.thumbnail} alt="" />}
          <div>
            <h2>{view.title}</h2>
            <Loading text={t("pages.links.loading")} />
          </div>
        </div>
      )}
      {probe.state === "error" && (
        <ErrorBox error={probe.error} onRetry={() => browse.retry(view.id)} />
      )}
      {probe.state === "ready" && (
        <VideoForm
          info={probe.info}
          options={probe.options}
          dir={view.dir}
          name={view.name}
          setOptions={(patch) => browse.setVideoOptions(view.id, patch)}
          setDir={(dir) => browse.setVideoFile(view.id, { dir })}
          setName={(name) => browse.setVideoFile(view.id, { name })}
          // Остаёмся в ленте: на карточке появится «В очереди».
          onQueued={browse.back}
          onListed={browse.back}
        />
      )}
    </>
  );
}

/** Плейлист или все видео канала — тот же вид, что на странице «Ссылки» (этап 5). */
function PlaylistScreen({ view }: { view: Extract<BrowseView, { kind: "playlist" }> }) {
  const { t } = useTranslation();
  const browse = useBrowse();
  const current = browse.playlist.current;
  if (view.status === "ready" && current) {
    return (
      <PlaylistContext.Provider value={browse.playlist}>
        <PlaylistView playlist={current} />
      </PlaylistContext.Provider>
    );
  }
  return (
    <>
      <BackButton />
      {view.status === "error" ? (
        <ErrorBox error={view.error} onRetry={() => browse.retry(view.id)} />
      ) : (
        <Loading
          text={t("pages.search.loadingPlaylist", { title: view.title })}
          hint={t("pages.search.loadingPlaylistHint")}
        />
      )}
    </>
  );
}
