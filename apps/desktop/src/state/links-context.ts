import type { FormatOptions, VideoInfo } from "@ytd/shared";
import { createContext, useContext } from "react";

export type Probe =
  | { state: "idle" }
  | { state: "loading" }
  /** `error` — как пришло из Rust; переводится при показе (язык мог смениться). */
  | { state: "error"; error: unknown }
  | { state: "ready"; info: VideoInfo; options: FormatOptions };

/** Черновик страницы «Ссылки»: живёт выше роутера, поэтому не теряется при смене вкладки. */
export interface LinksDraft {
  url: string;
  probe: Probe;
  /** Своя папка; `null` — по умолчанию. */
  dir: string | null;
  /** Своё имя файла; пусто — название видео. */
  name: string;
}

export interface LinksContextValue {
  draft: LinksDraft;
  setUrl: (url: string) => void;
  /** Получить информацию о видео по ссылке. */
  show: (url: string) => void;
  setOptions: (patch: Partial<FormatOptions>) => void;
  setDir: (dir: string | null) => void;
  setName: (name: string) => void;
  /** Очистить страницу (после «Скачать»). */
  reset: () => void;
}

export const LinksContext = createContext<LinksContextValue | null>(null);

export function useLinks(): LinksContextValue {
  const ctx = useContext(LinksContext);
  if (!ctx) throw new Error("useLinks must be used inside <LinksProvider>");
  return ctx;
}
