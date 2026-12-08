import { api, describeError, type LogLevel } from "./api";

/** Пишет в консоль webview и в общий лог-файл приложения (через Rust, с маскировкой секретов). */
export function log(level: LogLevel, message: string): void {
  const consoleFn = level === "debug" ? console.debug : console[level];
  consoleFn(message);
  api.log(level, message).catch(() => {
    // Лог не должен ронять интерфейс.
  });
}

/** Необработанные ошибки интерфейса попадают в лог-файл, а не теряются. */
export function installGlobalErrorLogging(): void {
  window.addEventListener("error", (e) => {
    log("error", `${e.message} (${e.filename}:${e.lineno}:${e.colno})`);
  });
  window.addEventListener("unhandledrejection", (e) => {
    log("error", `unhandled rejection: ${describeError(e.reason)}`);
  });
}
