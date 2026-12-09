import type { ChannelTab, SearchKind, SearchOrder, UploadPeriod } from "@ytd/shared";
import {
  ArrowLeft,
  CircleUser,
  ListChecks,
  LoaderCircle,
  Package,
  Search,
  SlidersHorizontal,
} from "lucide-react";
import { type FormEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";

import { ErrorBox } from "../components/ErrorBox";
import { Segmented } from "../components/Segmented";
import { formatCount } from "../lib/format";
import { parseLinks } from "../lib/links";
import { useBatch } from "../state/batch-context";
import { useDeps } from "../state/deps-context";
import { useLinks } from "../state/links-context";
import { PlaylistContext, usePlaylist } from "../state/playlist-context";
import { type SearchView, useSearch } from "../state/search-context";
import { FeedBody } from "./FeedGrid";
import { PlaylistView } from "./PlaylistView";
import styles from "./SearchPage.module.css";
import { VideoForm } from "./VideoForm";

const PERIODS: UploadPeriod[] = ["any", "hour", "today", "week", "month", "year"];

/**
 * Поиск (этап 6, SRCH-1…SRCH-5): выдача карточками; поверх неё — экраны канала,
 * «Скачать…» (форма одного видео) и плейлиста. «Назад» возвращает к предыдущему.
 */
export function SearchPage() {
  const search = useSearch();
  const top = search.views.at(-1);
  // Текст поля — здесь: фильтры ищут то, что сейчас написано в поле.
  const [text, setText] = useState(search.query.text);
  return (
    <div className={styles.page}>
      <SearchBar text={text} setText={setText} />
      <ToolsNotice />
      {top ? <ViewScreen key={top.id} view={top} /> : <Results text={text} />}
    </div>
  );
}

function SearchBar({ text, setText }: { text: string; setText: (text: string) => void }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const search = useSearch();
  const links = useLinks();
  const batch = useBatch();
  const linksPlaylist = usePlaylist();

  // Вставили ссылку вместо запроса — откроем её на странице «Ссылки».
  const openLinks = (urls: string[]) => {
    linksPlaylist.close();
    if (urls.length === 1 && batch.items.length === 0) links.show(urls[0] ?? "");
    else batch.add(urls);
    setText("");
    void navigate("/links");
  };

  const onSubmit = (e: FormEvent) => {
    e.preventDefault();
    const { urls } = parseLinks(text);
    if (urls.length > 0 && /^\s*https?:\/\//i.test(text)) {
      openLinks(urls);
      return;
    }
    search.search({ ...search.query, text });
  };

  return (
    <form className={styles.searchBar} role="search" onSubmit={onSubmit}>
      <div className={styles.field}>
        <Search size={18} />
        <input
          type="search"
          value={text}
          placeholder={t("pages.search.placeholder")}
          aria-label={t("pages.search.placeholder")}
          onChange={(e) => setText(e.target.value)}
          spellCheck={false}
          autoFocus
        />
      </div>
      <button type="submit" data-variant="primary" disabled={!text.trim()}>
        {t("pages.search.submit")}
      </button>
    </form>
  );
}

/** Без yt-dlp поиск не работает. */
function ToolsNotice() {
  const { t } = useTranslation();
  const { overview } = useDeps();
  const missing = overview?.tools.some((s) => s.tool === "ytDlp" && !s.installed) ?? false;
  if (!missing) return null;
  return (
    <div className={styles.notice}>
      <Package size={18} />
      <span>{t("pages.search.needComponents")}</span>
      <Link to="/components" className={styles.noticeLink}>
        {t("pages.links.openComponents")}
      </Link>
    </div>
  );
}

/** Фильтры (SRCH-3) и выдача. Изменили фильтр — тот же запрос ищется заново. */
function Results({ text }: { text: string }) {
  const { t } = useTranslation();
  const search = useSearch();
  const { query, results } = search;
  const refine = (patch: { kind?: SearchKind; order?: SearchOrder; period?: UploadPeriod }) =>
    search.search({ ...query, ...patch, text });

  return (
    <>
      <div className={styles.filters}>
        <Segmented<SearchKind>
          value={query.kind}
          options={[
            ["video", t("pages.search.kind.video")],
            ["playlist", t("pages.search.kind.playlist")],
            ["channel", t("pages.search.kind.channel")],
          ]}
          onChange={(kind) => refine({ kind })}
        />
        <select
          value={query.order}
          aria-label={t("pages.search.orderLabel")}
          onChange={(e) => refine({ order: e.target.value as SearchOrder })}
        >
          <option value="relevance">{t("pages.search.order.relevance")}</option>
          <option value="popularity">{t("pages.search.order.popularity")}</option>
        </select>
        {query.kind === "video" && (
          <select
            value={query.period}
            aria-label={t("pages.search.periodLabel")}
            onChange={(e) => refine({ period: e.target.value as UploadPeriod })}
          >
            {PERIODS.map((p) => (
              <option key={p} value={p}>
                {t(`pages.search.period.${p}`)}
              </option>
            ))}
          </select>
        )}
      </div>
      {results ? <FeedBody feed={results} viewId={null} /> : <Hints />}
    </>
  );
}

/** Ещё ничего не искали: что здесь можно сделать. */
function Hints() {
  const { t } = useTranslation();
  const items = [
    { icon: Search, text: t("pages.search.hints.find") },
    { icon: SlidersHorizontal, text: t("pages.search.hints.actions") },
    { icon: CircleUser, text: t("pages.search.hints.channels") },
  ];
  return (
    <section className={styles.hints}>
      <h2>{t("pages.search.hints.title")}</h2>
      <ul>
        {items.map(({ icon: Icon, text }) => (
          <li key={text}>
            <Icon size={18} />
            <span>{text}</span>
          </li>
        ))}
      </ul>
      <p>{t("pages.search.hints.link")}</p>
    </section>
  );
}

function ViewScreen({ view }: { view: SearchView }) {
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
  const search = useSearch();
  return (
    <button type="button" className={styles.back} onClick={search.back}>
      <ArrowLeft size={18} /> {t("pages.search.back")}
    </button>
  );
}

function Loading({ text, hint }: { text: string; hint?: string }) {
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
function ChannelScreen({ view }: { view: Extract<SearchView, { kind: "channel" }> }) {
  const { t, i18n } = useTranslation();
  const search = useSearch();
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
      <div className={styles.filters}>
        <Segmented<ChannelTab>
          value={view.tab}
          options={[
            ["videos", t("pages.search.channel.videos")],
            ["playlists", t("pages.search.channel.playlists")],
          ]}
          onChange={(tab) => search.setChannelTab(view.id, tab)}
        />
        {view.tab === "videos" && header && (
          <button
            type="button"
            title={t("pages.search.channel.pickHint")}
            onClick={() => search.openPlaylist({ url: header.videosUrl, title: header.title })}
          >
            <ListChecks size={16} /> {t("pages.search.channel.pick")}
          </button>
        )}
      </div>
      {feed && <FeedBody feed={feed} viewId={view.id} inChannel />}
    </>
  );
}

/** «Скачать…» (SRCH-4): та же форма, что на странице «Ссылки». */
function VideoScreen({ view }: { view: Extract<SearchView, { kind: "video" }> }) {
  const { t } = useTranslation();
  const search = useSearch();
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
        <ErrorBox error={probe.error} onRetry={() => search.retry(view.id)} />
      )}
      {probe.state === "ready" && (
        <VideoForm
          info={probe.info}
          options={probe.options}
          dir={view.dir}
          name={view.name}
          setOptions={(patch) => search.setVideoOptions(view.id, patch)}
          setDir={(dir) => search.setVideoFile(view.id, { dir })}
          setName={(name) => search.setVideoFile(view.id, { name })}
          // Остаёмся в выдаче: на карточке появится «В очереди».
          onQueued={search.back}
          onListed={search.back}
        />
      )}
    </>
  );
}

/** Плейлист или все видео канала — тот же вид, что на странице «Ссылки» (этап 5). */
function PlaylistScreen({ view }: { view: Extract<SearchView, { kind: "playlist" }> }) {
  const { t } = useTranslation();
  const search = useSearch();
  const current = search.playlist.current;
  if (view.status === "ready" && current) {
    return (
      <PlaylistContext.Provider value={search.playlist}>
        <PlaylistView playlist={current} />
      </PlaylistContext.Provider>
    );
  }
  return (
    <>
      <BackButton />
      {view.status === "error" ? (
        <ErrorBox error={view.error} onRetry={() => search.retry(view.id)} />
      ) : (
        <Loading
          text={t("pages.search.loadingPlaylist", { title: view.title })}
          hint={t("pages.search.loadingPlaylistHint")}
        />
      )}
    </>
  );
}
