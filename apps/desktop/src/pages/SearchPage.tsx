import type { SearchKind, SearchOrder, UploadPeriod } from "@ytd/shared";
import { CircleUser, Search, SlidersHorizontal } from "lucide-react";
import { type FormEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

import { Segmented } from "../components/Segmented";
import { parseLinks } from "../lib/links";
import { useBatch } from "../state/batch-context";
import { BrowseContext } from "../state/browse-context";
import { useLinks } from "../state/links-context";
import { usePlaylist } from "../state/playlist-context";
import { useSearch } from "../state/search-context";
import { ToolsNotice, ViewScreen } from "./BrowseScreens";
import { FeedBody } from "./FeedGrid";
import styles from "./SearchPage.module.css";

const PERIODS: UploadPeriod[] = ["any", "hour", "today", "week", "month", "year"];

/**
 * Поиск (этап 6, SRCH-1…SRCH-5): выдача карточками; поверх неё — экраны канала,
 * «Скачать…» (форма одного видео) и плейлиста. «Назад» возвращает к предыдущему.
 */
export function SearchPage() {
  const { t } = useTranslation();
  const search = useSearch();
  const top = search.browse.views.at(-1);
  // Текст поля — здесь: фильтры ищут то, что сейчас написано в поле.
  const [text, setText] = useState(search.query.text);
  return (
    <BrowseContext.Provider value={search.browse}>
      <div className={styles.page}>
        <SearchBar text={text} setText={setText} />
        <ToolsNotice text={t("pages.search.needComponents")} />
        {top ? <ViewScreen key={top.id} view={top} /> : <Results text={text} />}
      </div>
    </BrowseContext.Provider>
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

/** Фильтры (SRCH-3) и выдача. Изменили фильтр — тот же запрос ищется заново. */
function Results({ text }: { text: string }) {
  const { t } = useTranslation();
  const search = useSearch();
  const { query } = search;
  const results = search.browse.feed;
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
      {results ? (
        <FeedBody feed={results} viewId={null} emptyText={t("pages.search.nothing")} />
      ) : (
        <Hints />
      )}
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
