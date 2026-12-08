// Единственное место, где интерфейс обращается к Rust через invoke() и слушает его события.
// Имена команд совпадают с функциями в src-tauri/src/commands.rs и deps.rs.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppInfo,
  DepsOverview,
  ErrorPayload,
  FolderKind,
  InstallProgress,
  Settings,
  Tool,
} from "@ytd/shared";

export type LogLevel = "error" | "warn" | "info" | "debug";

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  updateSettings: (settings: Settings) => invoke<Settings>("update_settings", { settings }),
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  openFolder: (kind: FolderKind) => invoke<void>("open_folder", { kind }),
  log: (level: LogLevel, message: string) => invoke<void>("log_from_ui", { level, message }),

  depsOverview: () => invoke<DepsOverview>("deps_overview"),
  depsCheckUpdates: () => invoke<DepsOverview>("deps_check_updates"),
  depsInstall: (tool: Tool) => invoke<DepsOverview>("deps_install", { tool }),
  depsInstallMissing: () => invoke<DepsOverview>("deps_install_missing"),
  depsRollback: (tool: Tool) => invoke<DepsOverview>("deps_rollback", { tool }),
};

/** События из Rust (src-tauri/src/deps.rs). Возвращают функцию отписки. */
export const events = {
  onDepsProgress: (cb: (p: InstallProgress) => void): Promise<UnlistenFn> =>
    listen<InstallProgress>("deps:progress", (e) => cb(e.payload)),
  onDepsChanged: (cb: (o: DepsOverview) => void): Promise<UnlistenFn> =>
    listen<DepsOverview>("deps:changed", (e) => cb(e.payload)),
};

/** Ошибки команд приходят из Rust в виде ErrorPayload { code, message }. */
export function isErrorPayload(e: unknown): e is ErrorPayload {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

export function describeError(e: unknown): string {
  if (isErrorPayload(e)) return `${e.code}: ${e.message}`;
  if (e instanceof Error) return `${e.name}: ${e.message}`;
  return String(e);
}
