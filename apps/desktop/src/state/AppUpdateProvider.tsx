import type { AppUpdate, AppUpdateProgress } from "@ytd/shared";
import { type ReactNode, useCallback, useEffect, useState } from "react";

import { api, describeError, events } from "../lib/api";
import { log } from "../lib/logger";
import { useErrorText } from "../lib/useErrorText";
import { AppUpdateContext } from "./app-update-context";

/** Обновление самого приложения (UPD-6). Проверку в фоне делает Rust (app_update.rs). */
export function AppUpdateProvider({ children }: { children: ReactNode }) {
  const errorText = useErrorText();
  const [update, setUpdate] = useState<AppUpdate | null>(null);
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<AppUpdateProgress | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const subscriptions = [
      events.onAppUpdateAvailable(setUpdate),
      events.onAppUpdateProgress(setProgress),
    ];
    api
      .appUpdateStatus()
      .then((u) => u && setUpdate(u))
      .catch((e: unknown) => log("error", `app update status failed: ${describeError(e)}`));
    return () => {
      for (const s of subscriptions) void s.then((unlisten) => unlisten());
    };
  }, []);

  const check = useCallback(async () => {
    setError(null);
    setChecking(true);
    try {
      const found = await api.appUpdateCheck();
      setUpdate(found);
      return found;
    } catch (e) {
      setError(errorText(e));
      throw e;
    } finally {
      setChecking(false);
    }
  }, [errorText]);

  const install = useCallback(async () => {
    setError(null);
    setInstalling(true);
    setProgress(null);
    try {
      // При успехе приложение перезапустится (на Windows — через установщик).
      await api.appUpdateInstall();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setInstalling(false);
    }
  }, [errorText]);

  const value = { update, checking, installing, progress, error, check, install };
  return <AppUpdateContext.Provider value={value}>{children}</AppUpdateContext.Provider>;
}
