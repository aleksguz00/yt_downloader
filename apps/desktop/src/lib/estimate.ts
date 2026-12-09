// Примерный размер файла до скачивания: повторяет (упрощённо) выбор формата,
// который делает yt-dlp с аргументами из crates/core/src/ytdlp/format.rs.
// Только для подсказки «≈ 85 МБ» — настоящий выбор делает yt-dlp.

import type { AudioTrack, FormatOptions, VideoCodec, VideoFormat, VideoInfo } from "@ytd/shared";

/** Порядок кодеков yt-dlp по умолчанию: лучшее сжатие — раньше. */
const DEFAULT_CODEC_ORDER: VideoCodec[] = ["av1", "vp9", "h264", "other"];

/** Разные высоты кадра, от большей к меньшей. */
export function availableHeights(info: VideoInfo): number[] {
  return [...new Set(info.videoFormats.map((f) => f.height))].sort((a, b) => b - a);
}

/** Как `-S res:N`: лучшее не выше `limit`, а если такого нет — ближайшее большее. */
export function chooseHeight(heights: number[], limit: number | null): number | null {
  if (heights.length === 0) return null;
  const sorted = [...heights].sort((a, b) => b - a);
  if (limit === null) return sorted[0] ?? null;
  return sorted.find((h) => h <= limit) ?? sorted[sorted.length - 1] ?? null;
}

function effectiveCodec(o: FormatOptions): FormatOptions["codec"] {
  return o.container === "webm" && o.codec === "compatibility" ? "auto" : o.codec;
}

function preferredVideoCodec(o: FormatOptions): VideoCodec {
  return o.container === "webm" ? "vp9" : "h264";
}

export function pickVideo(info: VideoInfo, o: FormatOptions): VideoFormat | null {
  const codec = effectiveCodec(o);
  const preferred = preferredVideoCodec(o);
  let candidates = info.videoFormats;
  // «Совместимость»: держимся за H.264 даже ценой разрешения.
  if (codec === "compatibility") {
    const own = candidates.filter((f) => f.codec === preferred);
    if (own.length > 0) candidates = own;
  }
  const height = chooseHeight(
    candidates.map((f) => f.height),
    o.maxHeight,
  );
  const sameHeight = candidates.filter((f) => f.height === height);
  const rank = (f: VideoFormat) => DEFAULT_CODEC_ORDER.indexOf(f.codec);
  sameHeight.sort(
    (a, b) =>
      (codec !== "quality" ? Number(b.codec === preferred) - Number(a.codec === preferred) : 0) ||
      (b.fps ?? 0) - (a.fps ?? 0) ||
      Number(b.hdr) - Number(a.hdr) ||
      rank(a) - rank(b),
  );
  return sameHeight[0] ?? null;
}

export function pickAudio(info: VideoInfo, o: FormatOptions): AudioTrack | null {
  const audioOnly = o.mode === "audioOnly";
  const preferred =
    (audioOnly && (o.audioFormat === "opus" || o.audioFormat === "flac")) ||
    (!audioOnly && o.container === "webm")
      ? "opus"
      : "aac";
  const useCodec = audioOnly || o.container === "webm" || o.codec !== "quality";
  const stereo = audioOnly || effectiveCodec(o) === "compatibility";
  const tracks = [...info.audioTracks].sort(
    (a, b) =>
      (stereo ? Number(b.channels === 2) - Number(a.channels === 2) : 0) ||
      (useCodec ? Number(b.codec === preferred) - Number(a.codec === preferred) : 0) ||
      (b.size ?? 0) - (a.size ?? 0),
  );
  return tracks[0] ?? null;
}

/** Байты; `null` — неизвестно (у потоковых форматов YouTube размер не сообщает). */
export function estimateSize(info: VideoInfo, o: FormatOptions): number | null {
  if (o.mode === "audioOnly") return pickAudio(info, o)?.size ?? null;
  const video = pickVideo(info, o);
  if (!video || video.size === null) return null;
  if (o.mode === "videoOnly") return video.size;
  return video.size + (pickAudio(info, o)?.size ?? 0);
}
