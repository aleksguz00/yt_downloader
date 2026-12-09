const UNITS = {
  ru: ["Б", "КБ", "МБ", "ГБ"],
  en: ["B", "KB", "MB", "GB"],
} as const;

/** 41213724 → «39,3 МБ» / «39.3 MB». */
export function formatBytes(bytes: number, lang: string): string {
  const units = lang.startsWith("ru") ? UNITS.ru : UNITS.en;
  let value = bytes;
  let i = 0;
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024;
    i++;
  }
  const digits = i === 0 || value >= 100 ? 0 : 1;
  const num = new Intl.NumberFormat(lang, { maximumFractionDigits: digits }).format(value);
  return `${num} ${units[i]}`;
}

/** Unix-время (секунды) → «5 минут назад» / «5 minutes ago». */
export function formatRelative(unixSeconds: number, lang: string, nowMs = Date.now()): string {
  const diff = Math.round(unixSeconds - nowMs / 1000);
  const rtf = new Intl.RelativeTimeFormat(lang, { numeric: "auto" });
  const abs = Math.abs(diff);
  if (abs < 60) return rtf.format(0, "second");
  if (abs < 3600) return rtf.format(Math.round(diff / 60), "minute");
  if (abs < 86400) return rtf.format(Math.round(diff / 3600), "hour");
  return rtf.format(Math.round(diff / 86400), "day");
}

/** 65 → «1:05», 3725 → «1:02:05». */
export function formatDuration(seconds: number): string {
  const total = Math.max(0, Math.round(seconds));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
}

/** 1234567 → «1,2 млн» / «1.2M». */
export function formatCount(n: number, lang: string): string {
  return new Intl.NumberFormat(lang, { notation: "compact", maximumFractionDigits: 1 }).format(n);
}

/** «2014-04-23» → «23 апр. 2014 г.» / «Apr 23, 2014». */
export function formatDate(isoDate: string, lang: string): string {
  const [y, m, d] = isoDate.split("-").map(Number);
  if (!y || !m || !d) return isoDate;
  return new Intl.DateTimeFormat(lang, { dateStyle: "medium" }).format(new Date(y, m - 1, d));
}
