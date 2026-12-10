#!/usr/bin/env bash
# Builds the app and installs it for the current user on Linux, without a package manager:
#   command        ~/.local/bin/yt-downloader
#   launcher entry ~/.local/share/applications/yt-downloader.desktop
#   icons          ~/.local/share/icons/hicolor/<size>/apps/yt-downloader.png
# Settings, history and components stay where they are (shared with `pnpm dev`).
#
# Usage: scripts/install-linux.sh             build and install (or update)
#        scripts/install-linux.sh --no-build  install the binary that is already built
#        scripts/install-linux.sh --uninstall remove the command, launcher entry and icons
set -euo pipefail

NAME=yt-downloader
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
APPS_DIR="$DATA_DIR/applications"
ICON_DIR="$DATA_DIR/icons/hicolor"
ICON_SRC="$ROOT/apps/desktop/src-tauri/icons"
# size directory -> source file
ICONS=("32x32:32x32.png" "64x64:64x64.png" "128x128:128x128.png" "256x256:128x128@2x.png" "512x512:icon.png")

refresh_caches() {
  update-desktop-database -q "$APPS_DIR" 2>/dev/null || true
  gtk-update-icon-cache -q -t "$ICON_DIR" 2>/dev/null || true
}

if [[ "${1:-}" == "--uninstall" ]]; then
  rm -f "$BIN_DIR/$NAME" "$APPS_DIR/$NAME.desktop"
  for icon in "${ICONS[@]}"; do rm -f "$ICON_DIR/${icon%%:*}/apps/$NAME.png"; done
  refresh_caches
  echo "Removed. Settings and downloads are kept."
  exit 0
fi

if [[ "${1:-}" != "--no-build" ]]; then
  # Only the binary with the UI inside: installers are built by CI (release.yml).
  (cd "$ROOT" && pnpm tauri build --no-bundle)
fi

BINARY="$ROOT/target/release/ytd-desktop"
[[ -x "$BINARY" ]] || { echo "No binary at $BINARY — build first." >&2; exit 1; }

# Window app_id on Wayland (class in Hyprland) = name of the executable, so it matches the entry.
install -Dm755 "$BINARY" "$BIN_DIR/$NAME"
for icon in "${ICONS[@]}"; do
  install -Dm644 "$ICON_SRC/${icon#*:}" "$ICON_DIR/${icon%%:*}/apps/$NAME.png"
done

mkdir -p "$APPS_DIR"
cat > "$APPS_DIR/$NAME.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=YT Downloader
GenericName=Video Downloader
GenericName[ru]=Загрузчик видео
Comment=Save videos and audio to your computer (yt-dlp GUI)
Comment[ru]=Сохранение видео и аудио на компьютер (оболочка для yt-dlp)
Exec="$BIN_DIR/$NAME"
Icon=$NAME
Terminal=false
Categories=AudioVideo;Video;
Keywords=youtube;video;download;yt-dlp;ютуб;видео;скачать;
StartupWMClass=$NAME
EOF

refresh_caches
version="$(grep -m1 '^version' "$ROOT/Cargo.toml" | cut -d'"' -f2)"
echo "Installed YT Downloader $version: run '$NAME' or find it in the app launcher."
case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) echo "Note: $BIN_DIR is not in PATH — add it to run '$NAME' from a terminal." ;;
esac
