// Единственное место, где интерфейс обращается к Rust через invoke().
// Имена команд совпадают с функциями в src-tauri/src/commands.rs.

import { invoke } from "@tauri-apps/api/core";
import type { AppInfo, ErrorPayload, FolderKind, Settings } from "@ytd/shared";

export type LogLevel = "error" | "warn" | "info" | "debug";

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  updateSettings: (settings: Settings) => invoke<Settings>("update_settings", { settings }),
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  openFolder: (kind: FolderKind) => invoke<void>("open_folder", { kind }),
  log: (level: LogLevel, message: string) => invoke<void>("log_from_ui", { level, message }),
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
