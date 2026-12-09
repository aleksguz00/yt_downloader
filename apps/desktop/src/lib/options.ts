import type { AudioFormat, CodecPreference, Container } from "@ytd/shared";

/** Варианты форматов в порядке показа (подписи кодеков — в i18n: format.codec.*). */
export const CONTAINERS: Container[] = ["mp4", "mkv", "webm"];
export const AUDIO_FORMATS: AudioFormat[] = ["mp3", "m4a", "opus", "flac"];
export const CODECS: CodecPreference[] = ["auto", "compatibility", "quality"];

/** Названия форматов — имена собственные, не переводятся. */
export const AUDIO_FORMAT_LABEL: Record<AudioFormat, string> = {
  mp3: "MP3",
  m4a: "M4A (AAC)",
  opus: "Opus",
  flac: "FLAC",
};
