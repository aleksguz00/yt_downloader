import type { AppInfo, Settings } from "@ytd/shared";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";

import { FullscreenMessage } from "../components/FullscreenMessage";
import i18n from "../i18n";
import { resolveLanguage } from "../i18n/locale";
import { api, describeError } from "../lib/api";
import { log } from "../lib/logger";
import { useApplyTheme } from "../lib/theme";
import { SettingsContext } from "./settings-context";

interface Loaded {
  settings: Settings;
  appInfo: AppInfo;
}

/**
 * Загружает настройки из Rust при старте, применяет тему и язык,
 * отдаёт настройки всем экранам через контекст.
 */
export function SettingsProvider({ children }: { children: ReactNode }) {
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [loadError, setLoadError] = useState<unknown>(null);
  // Последние запрошенные настройки — чтобы быстрые изменения подряд не затирали друг друга.
  const latest = useRef<Settings | null>(null);

  useEffect(() => {
    Promise.all([api.getSettings(), api.getAppInfo()])
      .then(([settings, appInfo]) => {
        latest.current = settings;
        setLoaded({ settings, appInfo });
      })
      .catch((e: unknown) => {
        log("error", `failed to load settings: ${describeError(e)}`);
        setLoadError(e);
      });
  }, []);

  const theme = loaded?.settings.theme ?? "system";
  const language = loaded?.settings.language ?? "system";
  useApplyTheme(theme);
  useEffect(() => {
    const lng = resolveLanguage(language, navigator.language);
    document.documentElement.lang = lng;
    void i18n.changeLanguage(lng);
  }, [language]);

  const updateSettings = useCallback(async (change: (current: Settings) => Settings) => {
    if (!latest.current) return;
    const next = change(latest.current);
    latest.current = next;
    // Оптимистично: интерфейс меняется сразу, не дожидаясь записи на диск.
    setLoaded((prev) => (prev ? { ...prev, settings: next } : prev));
    try {
      const saved = await api.updateSettings(next);
      latest.current = saved;
      setLoaded((prev) => (prev ? { ...prev, settings: saved } : prev));
    } catch (e) {
      log("warn", `settings update rejected: ${describeError(e)}`);
      // Откат к тому, что реально сохранено.
      const actual = await api.getSettings();
      latest.current = actual;
      setLoaded((prev) => (prev ? { ...prev, settings: actual } : prev));
      throw e;
    }
  }, []);

  if (loadError) {
    return (
      <FullscreenMessage title={i18n.t("errors.startFailed")} details={describeError(loadError)} />
    );
  }
  if (!loaded) return <FullscreenMessage title={i18n.t("common.loading")} />;

  return (
    <SettingsContext.Provider value={{ ...loaded, updateSettings }}>
      {children}
    </SettingsContext.Provider>
  );
}
