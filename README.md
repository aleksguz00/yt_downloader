# YouTube Downloader (рабочее название)

Кроссплатформенное (Linux + Windows) десктопное приложение для поиска и скачивания видео с YouTube
в папку на компьютере. В будущем — браузерное расширение, которое работает в связке с десктопным приложением.

> Статус: **этап 3 — скачивание по одной ссылке**: вставили ссылку → предпросмотр → выбор качества, формата,
> папки и имени → очередь загрузок с прогрессом и отменой. Компоненты (yt-dlp, ffmpeg, Deno) приложение ставит и обновляет само.
> Само приложение тоже обновляется из GitHub Releases (Windows-установщик, AppImage).
> Актуальный прогресс — в [docs/ROADMAP.md](docs/ROADMAP.md).

## Идея

Скачивать с YouTube должно быть так же просто, как смотреть: нашёл видео прямо в приложении,
нажал «Скачать», файл оказался в нужной папке с нужным именем. Без консоли, без ручных обновлений
утилит, одинаково на Linux и Windows.

## Основные возможности (целевые)

- **Поиск по YouTube внутри приложения** — выдача карточками как на YouTube: превью, название,
  длительность, канал, просмотры, дата.
- **Скачивание по ссылке** — одной или сразу **списком ссылок**, одной кнопкой.
  Папку можно задать для всего списка и отдельно для любого элемента.
- **Папка по умолчанию — системные «Загрузки»**, если пользователь нигде ничего не указал.
- **Имя файла** — своё или оригинальное название видео.
- **Режимы**: видео со звуком, только аудио, только видеодорожка; выбор качества и формата.
- **Плейлисты** — по ссылке или через поиск; выбор и **сортировка видео перед скачиванием**;
  **шаблоны имён** (`1, 2, 3…`, `01 - Название`, оригинальные названия, свой шаблон);
  скачивание отдельными файлами **или склейка в одно видео** (с главами).
- **Аккаунт** — подписки, рекомендации, «Смотреть позже», свои плейлисты (через cookies браузера).
- **Автообновление yt-dlp** — приложение само следит за выходом новых версий и ставит их,
  чтобы скачивание не ломалось при изменениях на стороне YouTube; возможен откат.
- В будущем: **просмотр видео в приложении** и **браузерное расширение**.

Подробное описание требований — [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md).

## Технологии

| Слой | Технология |
|---|---|
| Оболочка приложения | [Tauri 2](https://tauri.app) (Rust) — нативное окно на WebView2 (Windows) / WebKitGTK (Linux) |
| Интерфейс | TypeScript + React + Vite |
| Ядро (очередь, процессы, файлы) | Rust (`tokio`), отдельный crate без зависимости от Tauri |
| Скачивание и извлечение данных | [yt-dlp](https://github.com/yt-dlp/yt-dlp) (standalone-бинарник, управляется приложением) |
| Склейка / конвертация | [ffmpeg](https://ffmpeg.org) |
| JS-рантайм для yt-dlp | [Deno](https://deno.com) (нужен yt-dlp для полноценной работы с YouTube) |
| Хранение истории и настроек | SQLite + JSON-настройки |
| Браузерное расширение (позже) | WebExtension (TypeScript), связь с приложением через Native Messaging |

Обоснование выбора — [docs/adr/0001-tech-stack.md](docs/adr/0001-tech-stack.md),
устройство системы — [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Платформы

- Linux x64 — AppImage, `.deb`, `.rpm` (позже, возможно, AUR).
- Windows 10/11 x64 — установщик (NSIS/MSI).
- macOS — не цель, но архитектура не должна её исключать.

## Структура репозитория (целевая)

```
apps/
  desktop/          Tauri-приложение (src/ — React UI, src-tauri/ — Rust-обвязка)
  extension/        браузерное расширение (позже)
crates/
  core/             ядро: очередь, запуск yt-dlp/ffmpeg, зависимости, настройки
  native-host/      Native Messaging хост для расширения (позже)
packages/
  shared/           общие TS-типы и протокол (desktop UI ↔ расширение)
  ui/               общие UI-компоненты (позже, если понадобятся расширению)
docs/               документация, план, ADR
```

## Сборка и запуск

### Что нужно установить

- **Node.js 20.19+** (рекомендуется 22 или 24 LTS) и **pnpm**
- **Rust** (stable) — `rustup` или пакет дистрибутива
- Системные библиотеки для Tauri:
  - **Arch / CachyOS:** `sudo pacman -S --needed webkit2gtk-4.1 base-devel curl wget file openssl librsvg`
  - **Ubuntu / Debian:** `sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`
  - **Fedora:** `sudo dnf install webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel librsvg2-devel` и группу `c-development`
  - **Windows:** [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) (компонент «Desktop development with C++»); WebView2 уже есть в Windows 10/11

### Запуск

```bash
pnpm install     # один раз и после смены зависимостей
pnpm dev         # приложение в режиме разработки
pnpm build       # установщики → target/release/bundle/
```

Первый `pnpm dev` долгий (несколько минут): компилируются Rust-зависимости. Дальше — секунды.

### Установщики без локальной сборки (в том числе для Windows)

GitHub → **Actions** → **Release builds** → **Run workflow**. Примерно через 15–20 минут на странице
запуска, в разделе **Artifacts**, появятся `installers-windows` (`.exe`-установщик и `.msi`) и
`installers-linux` (`.deb`, `.rpm`, AppImage). Релиз при этом не создаётся — это для проверки.

Установщик не подписан сертификатом, поэтому Windows SmartScreen при первом запуске предупредит
о неизвестном приложении: «Подробнее» → «Выполнить в любом случае».

На CachyOS/Arch удобнее всего пакет pacman из локальной сборки:
`pnpm build`, затем `cd target/release/bundle/pacman && makepkg -si`.

### Выпуск новой версии (и автообновление у пользователей)

Приложение раз в 12 часов проверяет последний **опубликованный** релиз на GitHub и предлагает
обновиться (Windows-установщик и AppImage обновляются сами; deb/rpm/pacman — ссылкой на релиз).
Подробности и устройство — [ADR 0002](docs/adr/0002-app-auto-update.md).

1. `pnpm version:set 0.2.0` — номер версии меняется во всех файлах.
2. `git commit -am "Версия 0.2.0" && git tag v0.2.0 && git push && git push origin v0.2.0`
3. Через ~20 минут в GitHub → **Releases** появится **черновик** с установщиками и `latest.json`.
   Проверьте установщик, при желании поправьте описание («что нового» увидят пользователи)
   и нажмите **Publish release**. С этого момента установленные копии предложат обновиться.

**Номер версии** — `MAJOR.MINOR.PATCH` ([SemVer](https://semver.org/lang/ru/)). Пока до 1.0:
новые возможности (этап roadmap) → `0.MINOR+1.0` (0.1.0 → 0.2.0), только исправления →
`0.x.PATCH+1` (0.2.0 → 0.2.1). `1.0.0` — финальный релиз (этап 8). После 1.0: исправления →
PATCH, новые возможности без поломок → MINOR, несовместимые изменения → MAJOR.
Версия на GitHub (тег) и в программе должны совпадать — CI это проверяет.

**Ключ подписи обновлений** (`~/.tauri/ytd-updater.key` и пароль) храните с резервной копией:
без него установленные копии не примут ни одного обновления.

Остальные команды — в [AGENTS.md](AGENTS.md#команды).

### Где приложение хранит данные

| | Linux | Windows |
|---|---|---|
| Настройки | `~/.config/io.github.ytdownloader.desktop/settings.json` | `%APPDATA%\io.github.ytdownloader.desktop\settings.json` |
| Логи | `~/.local/share/io.github.ytdownloader.desktop/logs/` | `%LOCALAPPDATA%\io.github.ytdownloader.desktop\logs\` |
| Компоненты (yt-dlp, ffmpeg, Deno) | `~/.local/share/io.github.ytdownloader.desktop/bin/` | `%LOCALAPPDATA%\io.github.ytdownloader.desktop\bin\` |

## Документация

- [docs/ROADMAP.md](docs/ROADMAP.md) — план и отметки о выполнении
- [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md) — функциональные требования
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — архитектура
- [docs/adr/](docs/adr/) — архитектурные решения
- [AGENTS.md](AGENTS.md) — правила для ИИ-агентов и контрибьюторов

## Правовая оговорка

Скачивание контента с YouTube может нарушать Условия использования YouTube и авторские права.
Приложение предназначено для личного использования: скачивайте только то, на что у вас есть права
(собственные видео, контент под свободными лицензиями и т. п.).
