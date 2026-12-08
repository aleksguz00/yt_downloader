import type { AppInfo, Settings } from "@ytd/shared";
import { createContext, useContext } from "react";

export interface SettingsContextValue {
  settings: Settings;
  appInfo: AppInfo;
  /** Изменить настройки: функция получает текущие и возвращает новые. Сохраняется сразу. */
  updateSettings: (change: (current: Settings) => Settings) => Promise<void>;
}

export const SettingsContext = createContext<SettingsContextValue | null>(null);

export function useSettings(): SettingsContextValue {
  const ctx = useContext(SettingsContext);
  if (!ctx) throw new Error("useSettings must be used inside <SettingsProvider>");
  return ctx;
}
