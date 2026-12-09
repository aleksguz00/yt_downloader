import type {
  AudioFormat,
  CodecPreference,
  Container,
  DownloadSettings,
  FormatOptions,
  VideoInfo,
} from "@ytd/shared";

import { availableHeights, chooseHeight } from "./estimate";

/** Варианты форматов в порядке показа (подписи кодеков — в i18n: format.codec.*). */
export const CONTAINERS: Container[] = ["mp4", "mkv", "webm"];
export const AUDIO_FORMATS: AudioFormat[] = ["mp3", "m4a", "opus", "flac"];
export const CODECS: CodecPreference[] = ["auto", "compatibility", "quality"];
/** Пределы качества «не выше» (null — лучшее доступное): в настройках и для списка ссылок. */
export const QUALITY_OPTIONS = [null, 4320, 2160, 1440, 1080, 720, 480, 360] as const;

/** Названия форматов — имена собственные, не переводятся. */
export const AUDIO_FORMAT_LABEL: Record<AudioFormat, string> = {
  mp3: "MP3",
  m4a: "M4A (AAC)",
  opus: "Opus",
  flac: "FLAC",
};

/**
 * Качество конкретного видео (например, 1920 у вертикального) → ближайший пункт списка
 * не ниже него: «до 2160p» скачает те же 1920. Выше всех пунктов — «лучшее».
 */
export function snapQuality(height: number | null): number | null {
  if (height === null) return null;
  const options = QUALITY_OPTIONS.filter((h): h is NonNullable<typeof h> => h !== null);
  return options.filter((h) => h >= height).at(-1) ?? null;
}

/** Формат по умолчанию — из настроек приложения (DL-3e). */
export function defaultOptions(d: DownloadSettings): FormatOptions {
  return {
    mode: d.mode,
    maxHeight: d.maxHeight,
    container: d.container,
    audioFormat: d.audioFormat,
    codec: d.codec,
  };
}

/** То же для конкретного видео: качество — из реально доступных у него (DL-3a). */
export function videoOptions(info: VideoInfo, d: DownloadSettings): FormatOptions {
  return {
    ...defaultOptions(d),
    maxHeight: d.maxHeight === null ? null : chooseHeight(availableHeights(info), d.maxHeight),
  };
}
