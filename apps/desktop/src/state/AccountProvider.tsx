import type { Account, AccountFeed, BrowserInfo, LoginRequest } from "@ytd/shared";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";

import { api, describeError } from "../lib/api";
import { clearCache } from "../lib/cache";
import { log } from "../lib/logger";
import { AccountContext } from "./account-context";
import { useBrowseState } from "./useBrowseState";

/**
 * Вход в аккаунт и его разделы (этап 7). Живёт выше роутера: открытый раздел и экраны
 * поверх него не теряются при смене вкладки. Разделы загружаются, только когда открыта
 * страница «Аккаунт», — не при каждом запуске приложения.
 */
export function AccountProvider({ children }: { children: ReactNode }) {
  const browse = useBrowseState();
  const [account, setAccount] = useState<Account | null | undefined>(undefined);
  const [browsers, setBrowsers] = useState<BrowserInfo[]>([]);
  const [busy, setBusy] = useState<"login" | "check" | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [section, setSectionState] = useState<AccountFeed>("subscriptions");
  const sectionRef = useRef<AccountFeed>("subscriptions");
  // Последняя версия `browse.show`: через неё `showSection` остаётся одной и той же функцией
  // (страница вызывает её из эффекта при открытии).
  const showRef = useRef(browse.show);
  useEffect(() => {
    showRef.current = browse.show;
  });

  useEffect(() => {
    api
      .accountStatus()
      .then(setAccount)
      .catch((e: unknown) => {
        log("error", `account status failed: ${describeError(e)}`);
        setAccount(null);
      });
    api
      .accountBrowsers()
      .then(setBrowsers)
      .catch((e: unknown) => log("error", `browser list failed: ${describeError(e)}`));
  }, []);

  const showSection = useCallback((refresh = false) => {
    const feed = sectionRef.current;
    showRef.current(feed, { kind: "account", feed }, refresh ? "refresh" : "keep");
  }, []);

  const setSection = (next: AccountFeed) => {
    sectionRef.current = next;
    setSectionState(next);
    showSection();
  };

  /** Вошли или вышли: всё, что получено с прежним входом (или без него), забываем. */
  const changed = (next: Account | null) => {
    clearCache();
    browse.reset();
    setError(null);
    setAccount(next);
  };

  const login = async (request: LoginRequest) => {
    setBusy("login");
    setError(null);
    try {
      changed(await api.accountLogin(request));
      return true;
    } catch (e) {
      log("warn", `sign-in failed: ${describeError(e)}`);
      setError(e);
      return false;
    } finally {
      setBusy(null);
    }
  };

  const check = () => {
    setBusy("check");
    setError(null);
    api
      .accountCheck()
      .then(setAccount)
      .catch((e: unknown) => setError(e))
      .finally(() => setBusy(null));
  };

  const logout = () => {
    api
      .accountLogout()
      .then(() => changed(null))
      .catch((e: unknown) => setError(e));
  };

  const value = {
    account,
    browsers,
    busy,
    error,
    login,
    check,
    logout,
    section,
    setSection,
    showSection,
    browse,
  };
  return <AccountContext.Provider value={value}>{children}</AccountContext.Provider>;
}
