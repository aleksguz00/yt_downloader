// Единственное место, где интерфейс обращается к Rust через invoke() и слушает его события.
// Имена команд совпадают с функциями в src-tauri/src/commands.rs, deps.rs, jobs.rs, search.rs,
// account.rs, history.rs и app_update.rs.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  Account,
  AppInfo,
  AppUpdate,
  AppUpdateProgress,
  BrowserInfo,
  DepsOverview,
  DownloadRequest,
  ErrorPayload,
  FeedPage,
  FeedSource,
  FolderKind,
  HistoryEntry,
  InstallProgress,
  Job,
  LinkInfo,
  LoginRequest,
  PlanRequest,
  PlaylistPlan,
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

  /** Что по ссылке: видео с форматами или состав плейлиста. */
  probeUrl: (url: string) => invoke<LinkInfo>("probe_url", { url }),
  /** Страница выдачи поиска или вкладки канала; `offset` — сколько элементов уже показано. */
  feedPage: (source: FeedSource, offset: number, count: number) =>
    invoke<FeedPage>("feed_page", { source, offset, count }),
  /** Папка и итоговые имена файлов плейлиста (считает ядро — как при скачивании). */
  playlistPlan: (request: PlanRequest) => invoke<PlaylistPlan>("playlist_plan", { request }),
  jobsList: () => invoke<Job[]>("jobs_list"),
  jobsAdd: (request: DownloadRequest) => invoke<Job>("jobs_add", { request }),
  /** Несколько задач по порядку — очередь пришлёт один обновлённый список, а не сотню. */
  jobsAddMany: (requests: DownloadRequest[]) => invoke<Job[]>("jobs_add_many", { requests }),
  jobsCancel: (id: number) => invoke<void>("jobs_cancel", { id }),
  jobsRetry: (id: number) => invoke<void>("jobs_retry", { id }),
  jobsRemove: (id: number) => invoke<void>("jobs_remove", { id }),
  jobsClearFinished: () => invoke<void>("jobs_clear_finished"),
  /** Открыть скачанный файл программой по умолчанию. */
  jobsOpen: (id: number) => invoke<void>("jobs_open", { id }),
  /** Показать скачанный файл в файловом менеджере. */
  jobsReveal: (id: number) => invoke<void>("jobs_reveal", { id }),

  /** История загрузок, новые сверху. */
  historyList: () => invoke<HistoryEntry[]>("history_list"),
  /** Убрать записи из истории (файлы остаются на диске). */
  historyRemove: (ids: number[]) => invoke<void>("history_remove", { ids }),
  historyClear: () => invoke<void>("history_clear"),
  /** Поставить записи снова в очередь; результат обновит эти же записи. */
  historyRetry: (ids: number[]) => invoke<Job[]>("history_retry", { ids }),
  historyOpen: (id: number) => invoke<void>("history_open", { id }),
  /** Показать файл в папке (файла нет — открыть саму папку). */
  historyReveal: (id: number) => invoke<void>("history_reveal", { id }),
  /** Системное уведомление; не показывается, пока окно активно. `true` — показано. */
  notify: (title: string, body: string) => invoke<boolean>("notify", { title, body }),

  /** Текущий вход в аккаунт (без запросов в сеть); `null` — не вошли. */
  accountStatus: () => invoke<Account | null>("account_status"),
  /** Поддерживаемые браузеры и найден ли каждый на этом компьютере. */
  accountBrowsers: () => invoke<BrowserInfo[]>("account_browsers"),
  /** Войти: cookies проверяются и сохраняются, только если YouTube пустил. */
  accountLogin: (request: LoginRequest) => invoke<Account>("account_login", { request }),
  /** Проверить сохранённый вход заново. */
  accountCheck: () => invoke<Account>("account_check"),
  /** Выйти и удалить сохранённые данные входа. */
  accountLogout: () => invoke<void>("account_logout"),

  /** Найденное ранее обновление приложения (без запроса в сеть). */
  appUpdateStatus: () => invoke<AppUpdate | null>("app_update_status"),
  appUpdateCheck: () => invoke<AppUpdate | null>("app_update_check"),
  /** Скачать, установить и перезапустить (или открыть страницу релиза для deb/rpm/pacman). */
  appUpdateInstall: () => invoke<void>("app_update_install"),
};

/** События из Rust (src-tauri/src/deps.rs, jobs.rs, history.rs, app_update.rs). Возвращают функцию отписки. */
export const events = {
  onDepsProgress: (cb: (p: InstallProgress) => void): Promise<UnlistenFn> =>
    listen<InstallProgress>("deps:progress", (e) => cb(e.payload)),
  onDepsChanged: (cb: (o: DepsOverview) => void): Promise<UnlistenFn> =>
    listen<DepsOverview>("deps:changed", (e) => cb(e.payload)),
  /** Изменилась одна задача (статус, прогресс). */
  onJobUpdate: (cb: (job: Job) => void): Promise<UnlistenFn> =>
    listen<Job>("jobs:update", (e) => cb(e.payload)),
  /** Изменился состав очереди. */
  onJobsList: (cb: (jobs: Job[]) => void): Promise<UnlistenFn> =>
    listen<Job[]>("jobs:list", (e) => cb(e.payload)),
  /** Запись истории добавлена или обновлена. */
  onHistoryEntry: (cb: (entry: HistoryEntry) => void): Promise<UnlistenFn> =>
    listen<HistoryEntry>("history:entry", (e) => cb(e.payload)),
  /** Пользователь нажал на системное уведомление. */
  onNotificationClicked: (cb: () => void): Promise<UnlistenFn> =>
    listen("notification:clicked", () => cb()),
  onAppUpdateAvailable: (cb: (u: AppUpdate) => void): Promise<UnlistenFn> =>
    listen<AppUpdate>("app-update:available", (e) => cb(e.payload)),
  onAppUpdateProgress: (cb: (p: AppUpdateProgress) => void): Promise<UnlistenFn> =>
    listen<AppUpdateProgress>("app-update:progress", (e) => cb(e.payload)),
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
