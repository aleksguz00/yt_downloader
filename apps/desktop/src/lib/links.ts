// Разбор вставленного текста в список ссылок (BATCH-1).
// Только находит и нормализует ссылки; что по ссылке лежит — решает yt-dlp.

/** Ссылка начинается со схемы, `www.` или домена YouTube; кончается на пробеле или разделителе. */
const LINK_RE =
  /(?:https?:\/\/|www\.|(?:m\.|music\.)?youtube\.com\/|youtu\.be\/)[^\s,;'"<>()[\]{}|\\^`]+/gi;

/** Знаки, которыми обычно кончается предложение, а не ссылка. */
const TRAILING_RE = /[.!?:]+$/;

/**
 * Слипшиеся ссылки: однострочное поле выкидывает переводы строк (перетаскивание текста,
 * ввод без обработчика вставки) — «…v=abchttps://…». Без lookbehind: его нет в Safari < 16.4.
 */
const GLUED_RE = /(\S)(https?:\/\/)/gi;

const VIDEO_ID_RE = /^[\w-]{11}$/;

const YOUTUBE_HOSTS = new Set(["youtube.com", "youtube-nocookie.com"]);

export interface ParsedLinks {
  /** Ссылки без повторов, в порядке появления. */
  urls: string[];
  /** Сколько повторов отброшено. */
  duplicates: number;
}

function normalize(raw: string): string | null {
  const text = raw.replace(TRAILING_RE, "");
  const withScheme = /^https?:\/\//i.test(text) ? text : `https://${text}`;
  try {
    const url = new URL(withScheme);
    return url.hostname.includes(".") ? url.toString() : null;
  } catch {
    return null;
  }
}

/**
 * Ключ ссылки для поиска повторов: разные записи одного видео YouTube
 * (`watch?v=`, `youtu.be/`, `shorts/`, `m.`, `music.`…) дают один ключ.
 */
export function linkKey(url: string): string {
  let u: URL;
  try {
    u = new URL(url);
  } catch {
    return url.trim();
  }
  const host = u.hostname.toLowerCase().replace(/^(?:www\.|m\.|music\.)/, "");
  let id: string | null = null;
  if (host === "youtu.be") {
    id = u.pathname.split("/")[1] ?? null;
  } else if (YOUTUBE_HOSTS.has(host)) {
    if (u.pathname === "/watch") {
      id = u.searchParams.get("v");
    } else {
      id = /^\/(?:shorts|embed|live|v)\/([^/]+)/.exec(u.pathname)?.[1] ?? null;
    }
    const list = u.searchParams.get("list");
    if (!id && u.pathname === "/playlist" && list) return `list:${list}`;
  }
  if (id && VIDEO_ID_RE.test(id)) return `yt:${id}`;
  return `${host}${u.pathname.replace(/\/+$/, "")}${u.search}`;
}

/** Находит ссылки в любом тексте: по одной на строку, через пробелы, запятые или вперемешку с текстом. */
export function parseLinks(text: string): ParsedLinks {
  const urls: string[] = [];
  const seen = new Set<string>();
  let duplicates = 0;
  for (const match of text.replace(GLUED_RE, "$1 $2").matchAll(LINK_RE)) {
    const url = normalize(match[0]);
    if (!url) continue;
    const key = linkKey(url);
    if (seen.has(key)) {
      duplicates++;
      continue;
    }
    seen.add(key);
    urls.push(url);
  }
  return { urls, duplicates };
}

/**
 * Ссылка на видео, открытое из плейлиста (`watch?v=…&list=…`), → ссылка на весь плейлист.
 * `null` — плейлиста нет или его не открыть списком: миксы (`RD…`) YouTube собирает
 * на лету, «Смотреть позже» (`WL`) и «Понравившиеся» (`LL`) требуют входа.
 */
export function playlistUrlOf(url: string): string | null {
  let u: URL;
  try {
    u = new URL(url);
  } catch {
    return null;
  }
  const host = u.hostname.toLowerCase().replace(/^(?:www\.|m\.|music\.)/, "");
  const list = u.searchParams.get("list");
  if (!list || !(YOUTUBE_HOSTS.has(host) || host === "youtu.be")) return null;
  if (/^(?:RD|WL$|LL$)/.test(list)) return null;
  return `https://www.youtube.com/playlist?list=${encodeURIComponent(list)}`;
}
