import type { AppUpdate, AppUpdateProgress } from "@ytd/shared";
import { createContext, useContext } from "react";

export interface AppUpdateContextValue {
  /** Новая версия, если вышла. */
  update: AppUpdate | null;
  checking: boolean;
  installing: boolean;
  /** Прогресс скачивания обновления. */
  progress: AppUpdateProgress | null;
  /** Последняя ошибка проверки/установки (уже переведённая). */
  error: string | null;
  /** Проверить сейчас; возвращает найденное обновление или null. */
  check: () => Promise<AppUpdate | null>;
  install: () => Promise<void>;
}

export const AppUpdateContext = createContext<AppUpdateContextValue | null>(null);

export function useAppUpdate(): AppUpdateContextValue {
  const ctx = useContext(AppUpdateContext);
  if (!ctx) throw new Error("useAppUpdate must be used inside <AppUpdateProvider>");
  return ctx;
}
