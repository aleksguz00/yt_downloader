import type { SearchQuery } from "@ytd/shared";
import { createContext, useContext } from "react";

import type { BrowseState } from "./browse-context";

export interface SearchContextValue {
  /** Последний запрос вместе с фильтрами (SRCH-3). */
  query: SearchQuery;
  /** Искать. Пустой текст — только запомнить фильтры. */
  search: (query: SearchQuery) => void;
  /** Выдача и экраны поверх неё (канал, «Скачать…», плейлист). */
  browse: BrowseState;
}

export const SearchContext = createContext<SearchContextValue | null>(null);

export function useSearch(): SearchContextValue {
  const ctx = useContext(SearchContext);
  if (!ctx) throw new Error("useSearch must be used inside <SearchProvider>");
  return ctx;
}
