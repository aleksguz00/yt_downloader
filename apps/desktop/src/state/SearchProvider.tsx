import type { SearchQuery } from "@ytd/shared";
import { type ReactNode, useState } from "react";

import { SearchContext } from "./search-context";
import { useBrowseState } from "./useBrowseState";

const EMPTY_QUERY: SearchQuery = { text: "", kind: "video", order: "relevance", period: "any" };
/** Выдача — единственная лента верхнего уровня поиска. */
const RESULTS = "results";

/**
 * Поиск (этап 6). Живёт выше роутера: выдача, открытый канал и выбранное в плейлисте
 * не теряются при смене вкладки, а начатая загрузка продолжается.
 */
export function SearchProvider({ children }: { children: ReactNode }) {
  const browse = useBrowseState();
  const [query, setQuery] = useState<SearchQuery>(EMPTY_QUERY);

  const search = (q: SearchQuery) => {
    const text = q.text.trim();
    const next = { ...q, text };
    setQuery(next);
    if (!text) return;
    browse.closeAll();
    browse.show(RESULTS, { kind: "search", query: next }, "reload");
  };

  return (
    <SearchContext.Provider value={{ query, search, browse }}>{children}</SearchContext.Provider>
  );
}
