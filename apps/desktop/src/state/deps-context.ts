import type { DepsOverview, InstallProgress, Tool, ToolStatus } from "@ytd/shared";
import { createContext, useContext } from "react";

export interface DepsContextValue {
  overview: DepsOverview | null;
  /** Прогресс идущих установок (в том числе фонового автообновления). */
  progress: Partial<Record<Tool, InstallProgress>>;
  /** Инструменты, с которыми сейчас идёт операция, запущенная из интерфейса. */
  busy: Partial<Record<Tool, boolean>>;
  checking: boolean;
  /** Есть отсутствующие компоненты или обновления — значок в боковой панели. */
  needsAttention: boolean;
  setupDismissed: boolean;
  dismissSetup: () => void;
  /** Узнать последние версии; возвращает свежее состояние. */
  checkUpdates: () => Promise<DepsOverview>;
  install: (tool: Tool) => Promise<void>;
  installMissing: () => Promise<void>;
  rollback: (tool: Tool) => Promise<void>;
}

export const DepsContext = createContext<DepsContextValue | null>(null);

export function useDeps(): DepsContextValue {
  const ctx = useContext(DepsContext);
  if (!ctx) throw new Error("useDeps must be used inside <DepsProvider>");
  return ctx;
}

/** Встроенный компонент, который ещё не скачан. */
export function isMissingManaged(t: ToolStatus): boolean {
  return t.source === "managed" && !t.installed;
}

export function needsAttention(t: ToolStatus): boolean {
  return !t.installed || t.updateAvailable;
}
