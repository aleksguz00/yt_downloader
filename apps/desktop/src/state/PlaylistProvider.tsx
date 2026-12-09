import type { FormatOptions, PlaylistInfo } from "@ytd/shared";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

import { snapQuality } from "../lib/options";
import { isDownloadable, sortEntries } from "../lib/playlist";
import {
  type OpenPlaylist,
  PlaylistContext,
  type PlaylistSettings,
  type PlaylistSource,
} from "./playlist-context";
import { useSettings } from "./settings-context";

/**
 * Открытый плейлист (этап 5). Живёт выше роутера: выбор, порядок и настройки
 * не теряются при смене вкладки.
 */
export function PlaylistProvider({ children }: { children: ReactNode }) {
  const { settings } = useSettings();
  const { i18n } = useTranslation();
  const [current, setCurrent] = useState<OpenPlaylist | null>(null);

  const change = (fn: (p: OpenPlaylist) => OpenPlaylist) =>
    setCurrent((p) => (p === null ? p : fn(p)));

  const open = (
    info: PlaylistInfo,
    source: PlaylistSource,
    preset?: { options: FormatOptions; dir: string | null },
  ) => {
    const d = settings.downloads;
    const options: FormatOptions = preset
      ? { ...preset.options, maxHeight: snapQuality(preset.options.maxHeight) }
      : {
          mode: d.mode,
          maxHeight: d.maxHeight,
          container: d.container,
          audioFormat: d.audioFormat,
          codec: d.codec,
        };
    const playlistSettings: PlaylistSettings = {
      options,
      dir: preset?.dir ?? null,
      output: "files",
      subfolder: true,
      preset: "numberTitle",
      custom: "{n} - {title}",
      pad: true,
      mergedName: "",
    };
    setCurrent({
      info,
      byIndex: new Map(info.entries.map((e) => [e.index, e])),
      source,
      order: info.entries.map((e) => e.index),
      selected: new Set(info.entries.filter(isDownloadable).map((e) => e.index)),
      sort: "original",
      desc: false,
      settings: playlistSettings,
    });
  };

  const value = {
    current,
    open,
    close: () => setCurrent(null),
    sortBy: (sort: OpenPlaylist["sort"], desc: boolean) =>
      change((p) => ({
        ...p,
        sort,
        desc,
        order: sortEntries(p.info.entries, sort, desc, i18n.language),
      })),
    setOrder: (order: number[]) => change((p) => ({ ...p, order, sort: "manual" })),
    setSelected: (selected: Set<number>) => change((p) => ({ ...p, selected })),
    update: (patch: Partial<PlaylistSettings>) =>
      change((p) => ({ ...p, settings: { ...p.settings, ...patch } })),
    setOptions: (patch: Partial<FormatOptions>) =>
      change((p) => ({
        ...p,
        settings: { ...p.settings, options: { ...p.settings.options, ...patch } },
      })),
  };
  return <PlaylistContext.Provider value={value}>{children}</PlaylistContext.Provider>;
}
