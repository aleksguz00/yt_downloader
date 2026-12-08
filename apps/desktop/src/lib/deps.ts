import type { DependencySettings, Tool } from "@ytd/shared";

/** Какое поле настроек хранит источник инструмента. */
export const SOURCE_KEY = {
  ytDlp: "ytdlpSource",
  ffmpeg: "ffmpegSource",
  deno: "denoSource",
} as const satisfies Record<Tool, keyof DependencySettings>;

/** Отображаемые имена программ (не переводятся). */
export const TOOL_NAME: Record<Tool, string> = {
  ytDlp: "yt-dlp",
  ffmpeg: "FFmpeg",
  deno: "Deno",
};
