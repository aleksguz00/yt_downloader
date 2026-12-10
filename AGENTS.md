# AGENTS.md — инструкции для ИИ-агентов

Этот файл читают ИИ-агенты (Claude Code, Codex, Cursor и др.) и люди, впервые открывшие проект.
`CLAUDE.md` просто ссылается сюда — правьте только этот файл.

## Что за проект

Десктопное приложение (Linux + Windows) для поиска и скачивания видео с YouTube на базе yt-dlp.
Позже — браузерное расширение, которое передаёт задачи в десктопное приложение.
Обзор — [README.md](README.md).

## С чего начинать любую задачу

1. Прочитать [docs/ROADMAP.md](docs/ROADMAP.md) — понять текущий этап и что уже сделано.
2. Найти требование в [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md) (ID вида `DL-3`, `PL-4`).
3. Свериться с [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — в какой модуль ложится изменение.

## Обязательно после задачи

- Отметить выполненные пункты в `docs/ROADMAP.md` (`- [ ]` → `- [x]`), при частичном выполнении — `- [~]`
  с короткой пометкой, что осталось.
- Если появилась новая задача или изменились планы — добавить/изменить пункт в ROADMAP, а не держать в голове.
- Значимое архитектурное решение (новая библиотека, смена подхода, протокол) — записать ADR
  в `docs/adr/NNNN-короткое-имя.md` по шаблону ниже.
- Обновить раздел «Команды» в этом файле, если появились новые команды сборки/тестов.

## Стек

- **Tauri 2** (Rust) — оболочка; **React + TypeScript + Vite** — UI.
- **Rust-ядро** в `crates/core` — не зависит от Tauri (его же будет использовать `native-host` для расширения).
- **yt-dlp** (standalone-бинарник), **ffmpeg**, **Deno** — внешние зависимости, которые приложение
  скачивает и обновляет само в каталог данных приложения. В репозиторий бинарники **не коммитим**.
- Менеджер пакетов JS — **pnpm** (workspaces). Rust — cargo workspace.

## Команды

Все команды — из корня репозитория.

| Команда | Что делает |
|---|---|
| `pnpm install` | установить JS-зависимости всех пакетов |
| `pnpm dev` | запустить приложение в режиме разработки (Vite + Tauri, горячая перезагрузка UI) |
| `pnpm build` | собрать установщики в `target/release/bundle/` |
| `pnpm lint` / `pnpm format` / `pnpm format:check` | ESLint / Prettier |
| `pnpm typecheck` | проверка типов TypeScript во всех пакетах |
| `pnpm test` | тесты фронтенда (Vitest) |
| `pnpm gen:types` | сгенерировать TS-типы из Rust (`ts-rs`) в `packages/shared/src/generated` |
| `pnpm version:set X.Y.Z` | поменять версию приложения везде (источник — `Cargo.toml` `[workspace.package]`) |
| `cargo test --workspace` | тесты Rust (заодно перегенерирует TS-типы) |
| `cargo test -p ytd-core -- --ignored --nocapture` | настоящая установка компонентов с GitHub во временную папку (~190 МБ трафика) |
| `cargo test -p ytd-core real_download -- --ignored --nocapture` | настоящее скачивание через очередь (нужны компоненты, установленные приложением; Linux и Windows) |
| `cargo test -p ytd-core real_playlist -- --ignored --nocapture` | настоящий плейлист: состав, имя по шаблону с `{date}`, повторный запуск (PL-8), склейка в mp3 |
| `cargo test -p ytd-core real_search -- --ignored --nocapture` | настоящий поиск: видео, вторая страница, по просмотрам, плейлисты, каналы, вкладки канала (нужен yt-dlp, установленный приложением) |
| `YTD_TEST_BROWSER=firefox cargo test -p ytd-core real_account -- --ignored --nocapture` | настоящий вход и все разделы аккаунта; вместо браузера — `YTD_TEST_COOKIES=/путь/cookies.txt`, профиль — `YTD_TEST_PROFILE` (нужен вход в YouTube) |
| `cargo test -p ytd-core real_merge -- --ignored --nocapture` | склейка заранее подготовленных частей через ffmpeg приложения (без сети) |
| `cargo clippy --workspace --all-targets -- -D warnings` | линтер Rust |
| `cargo fmt --all` | форматирование Rust |

CI (`.github/workflows/ci.yml`) на каждый пуш в `main` гоняет проверки на Linux и Windows.
Установщики собирает `.github/workflows/release.yml` — вручную (Actions → Run workflow) или по тегу `v*`
(+ черновик релиза с подписанными обновлениями и `latest.json`). Как выпускать версию — README,
«Выпуск новой версии»; устройство автообновления — ADR 0002.

Уровень логов: переменная `YTD_LOG` (например `YTD_LOG=debug pnpm dev`).

Перед завершением задачи прогнать: `pnpm lint && pnpm format:check && pnpm typecheck && pnpm test`
и `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`.

## Структура кода

```
crates/core/src/          ядро (без Tauri)
  settings.rs             модель настроек, SettingsStore (JSON, атомарная запись)
  paths.rs                системная «Загрузки», цепочка выбора папки сохранения
  logging.rs, redact.rs   логи в файл + маскировка секретов
  error.rs                Error (внутри Rust) и ErrorPayload (уходит в UI)
  info.rs                 AppInfo, FolderKind
  process.rs              запуск внешних программ (без shell, без окна консоли на Windows)
  http.rs                 общий HTTP-клиент (reqwest + rustls/ring)
  fsutil.rs               атомарная запись, безопасный join путей из архивов
  naming.rs               санитизация имён файлов (Windows/Linux), «Имя (1)», шаблоны имён плейлиста
  playlist.rs             план плейлиста: папка и итоговые имена файлов (для предпросмотра)
  merge.rs                склейка плейлиста: ffprobe, совместимость частей, главы, запуск ffmpeg
  account.rs              вход в аккаунт: браузеры, разбор cookies.txt, AccountStore (вход, выход)
  history.rs              история загрузок HistoryStore (history.json): запись, повтор, удаление
  ytdlp/                  ЕДИНСТВЕННОЕ место запуска yt-dlp: mod.rs (command() — общие аргументы и
                          cookies входа; probe_link — видео или плейлист, download), feed.rs (поиск,
                          вкладки канала, разделы аккаунта постранично), account.rs (проверка входа),
                          format.rs (аргументы выбора формата), progress.rs (разбор прогресса), errors.rs
  jobs.rs                 очередь загрузок DownloadQueue (в т. ч. склейка плейлиста); JobEnv — связь с приложением
                          (job_finished — для истории)
  deps/                   менеджер yt-dlp/ffmpeg/Deno: platform.rs (что качать), github.rs,
                          download.rs (SHA256), archive.rs (zip/tar.xz), manifest.rs (deps.json)
apps/desktop/src-tauri/   Tauri-обвязка: main.rs (запуск), commands.rs (команды для UI),
                          deps.rs (команды компонентов + фоновая проверка обновлений),
                          jobs.rs (предпросмотр ссылки, план плейлиста, команды очереди, события jobs:*),
                          search.rs (страница выдачи поиска / вкладки канала / раздела аккаунта),
                          account.rs (вход в аккаунт, проверка, выход),
                          history.rs (команды истории, событие history:entry, уведомления notify),
                          app_update.rs (обновление самого приложения, события app-update:*)
apps/desktop/src/         интерфейс
  lib/api.ts              ЕДИНСТВЕННОЕ место вызовов invoke() — новые команды добавлять сюда
  lib/links.ts            разбор вставленного текста в список ссылок, ключ повтора видео
  lib/playlist.ts         плейлист: сортировка, диапазон «1-10, 15», шаблоны имён
  lib/feed.ts, cache.ts   лента карточек (страницы без повторов); кэш сведений в памяти (выдача, probe_url)
  lib/history.ts          история: фильтр, поиск, плейлисты одной строкой, дни
  lib/notify.ts           итог «прогона» очереди для уведомления (useQueueNotifications в JobsProvider)
  state/                  контексты: настройки (SettingsProvider), компоненты (DepsProvider),
                          очередь загрузок (JobsProvider), черновик «Ссылок» (LinksProvider),
                          список ссылок (BatchProvider), открытый плейлист (PlaylistProvider,
                          хук usePlaylistState), ленты карточек с экранами канала/видео/плейлиста
                          (хук useBrowseState, BrowseContext), поиск (SearchProvider), аккаунт
                          (AccountProvider: вход и разделы), обновление приложения (AppUpdateProvider)
  i18n/locales/*.json     переводы (ключи ru и en должны совпадать — проверяется тестом)
  pages/, components/     экраны и общие компоненты (стили — CSS Modules рядом с компонентом)
packages/shared/          общие TS-типы (generated/ — только через `pnpm gen:types`)
scripts/                  вспомогательные скрипты (set-version.mjs)
```

### Как добавить команду Rust → UI
1. Логика — в `crates/core`, тип для UI — с `#[derive(TS)] #[ts(export)]`.
2. Тонкая команда в `apps/desktop/src-tauri/src/commands.rs` + регистрация в `generate_handler!` (`main.rs`).
3. `pnpm gen:types`, экспорт типа в `packages/shared/src/index.ts`.
4. Обёртка в `apps/desktop/src/lib/api.ts`.
5. Если UI нужен доступ к плагину Tauri — минимальное разрешение в `src-tauri/capabilities/default.json`.

## Языки

- Документация, ROADMAP, ADR, тексты коммитов — **на русском**.
- Код, идентификаторы, комментарии в коде — **на английском**.
- Строки интерфейса — только через систему локализации (RU и EN), не хардкодить в компонентах.

## Правила кода

### Кроссплатформенность (Linux + Windows — обе платформы равноправны)
- Пути — только через `std::path::PathBuf` / Tauri path API; никаких склеек строк с `/` или `\`.
- Системные папки («Загрузки», данные приложения) — через `dirs` / Tauri path API, не хардкодить.
  На Linux «Загрузки» берутся из `XDG_DOWNLOAD_DIR`, на Windows — из Known Folders.
- Имена файлов санитизировать под Windows: запрещённые символы `<>:"/\|?*`, зарезервированные имена
  (`CON`, `NUL`, `COM1`…), точки/пробелы в конце, лимит длины пути. Санитизация — одна функция в ядре.
- Внешние процессы запускать **с массивом аргументов, без shell**. Никогда не подставлять пользовательский
  ввод (URL, имя файла) в строку команды.
- На Windows дочерние процессы запускать с `CREATE_NO_WINDOW`, чтобы не мигали консольные окна.
- Исполняемые файлы: учитывать суффикс `.exe` на Windows и права `+x` на Linux.

### Работа с yt-dlp
- Весь запуск yt-dlp — только через модуль-обёртку в `crates/core` (`ytdlp`). UI и другие модули
  не формируют аргументы yt-dlp сами.
- Структурированные данные получать в JSON (`-J`, `--flat-playlist`, `--print`), прогресс —
  через `--progress-template` + `--newline`. Не парсить человекочитаемый вывод.
- Не реализовывать собственный парсинг страниц YouTube — если yt-dlp что-то умеет, используем его.
- Любая ошибка yt-dlp должна доходить до пользователя понятным текстом + сырой лог доступен в «Подробнее».

### Безопасность и приватность
- Cookies / данные аккаунта — секрет: не логировать, не отправлять никуда, хранить с минимальными правами
  доступа (или в keyring ОС). В логах маскировать. yt-dlp получает их только через `ytdlp::command()`:
  он перезаписывает файл из `--cookies`, поэтому каждому запуску — своя копия (ADR 0005).
- Скачанные бинарники зависимостей проверять по контрольной сумме (SHA256 из релиза).
- Tauri capabilities — минимально необходимые; не открывать UI доступ к произвольному shell.

### Интерфейс
- Окно бывает и узким (пол-экрана, ~560 px содержимого), и развёрнутым на весь экран (1600+ px).
  Не ограничивать страницу маленьким `max-width` у левого края: на широком окне раскладка должна
  перестраиваться — через `@container content (min-width: …)` (контейнер — область содержимого
  в `Layout.module.css`, без бокового меню) или сетки `repeat(auto-fill, minmax(…))`.

### Общее
- Перед завершением задачи: код собирается, тесты и линтеры проходят. Если что-то не проверено — сказать прямо.
- Не добавлять зависимости без необходимости; новая крупная зависимость — повод для ADR.

## Шаблон ADR

```markdown
# NNNN. Заголовок решения

- Статус: предложено | принято | заменено NNNN
- Дата: ГГГГ-ММ-ДД

## Контекст
Какая проблема, какие ограничения.

## Решение
Что выбрали.

## Альтернативы
Что рассматривали и почему отказались.

## Последствия
Что становится проще, что сложнее, какие риски.
```
