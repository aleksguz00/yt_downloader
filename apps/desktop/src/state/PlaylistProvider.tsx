import type { ReactNode } from "react";

import { PlaylistContext } from "./playlist-context";
import { usePlaylistState } from "./usePlaylistState";

/**
 * Открытый плейлист (этап 5) — для страницы «Ссылки». Живёт выше роутера: выбор,
 * порядок и настройки не теряются при смене вкладки. У поиска — свой (SearchProvider).
 */
export function PlaylistProvider({ children }: { children: ReactNode }) {
  const value = usePlaylistState();
  return <PlaylistContext.Provider value={value}>{children}</PlaylistContext.Provider>;
}
