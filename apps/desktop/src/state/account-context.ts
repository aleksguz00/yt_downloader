import type { Account, AccountFeed, BrowserInfo, LoginRequest } from "@ytd/shared";
import { createContext, useContext } from "react";

import type { BrowseState } from "./browse-context";

/** Разделы аккаунта в порядке вкладок (ACC-2). */
export const ACCOUNT_FEEDS: AccountFeed[] = [
  "subscriptions",
  "recommended",
  "watchLater",
  "liked",
  "playlists",
  "history",
];

/** Разделы, которые целиком открываются как плейлист (отметить, порядок, склейка). */
export const FEED_PLAYLIST_URL: Partial<Record<AccountFeed, string>> = {
  watchLater: "https://www.youtube.com/playlist?list=WL",
  liked: "https://www.youtube.com/playlist?list=LL",
};

export interface AccountContextValue {
  /** `undefined` — ещё не узнали; `null` — не вошли. */
  account: Account | null | undefined;
  /** Браузеры для формы входа; пустой — ещё не узнали. */
  browsers: BrowserInfo[];
  /** Идёт вход или проверка входа. */
  busy: "login" | "check" | null;
  /** Ошибка последнего входа или проверки — как пришла из Rust. */
  error: unknown;
  /** Войти. `true` — вошли. */
  login: (request: LoginRequest) => Promise<boolean>;
  /** Проверить сохранённый вход (не отозвал ли его YouTube). */
  check: () => void;
  logout: () => void;
  section: AccountFeed;
  setSection: (section: AccountFeed) => void;
  /** Показать открытый раздел (загрузить, если его ещё нет); `refresh` — заново, мимо кэша. */
  showSection: (refresh?: boolean) => void;
  /** Разделы и экраны поверх них. */
  browse: BrowseState;
}

export const AccountContext = createContext<AccountContextValue | null>(null);

export function useAccount(): AccountContextValue {
  const ctx = useContext(AccountContext);
  if (!ctx) throw new Error("useAccount must be used inside <AccountProvider>");
  return ctx;
}

/** Выполнен ли вход. Без `AccountProvider` (тесты, отдельные окна) — нет. */
export function useSignedIn(): boolean {
  return !!useContext(AccountContext)?.account;
}
