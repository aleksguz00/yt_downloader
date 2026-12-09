import type { FormatOptions, PlaylistInfo } from "@ytd/shared";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { defaultOptions, snapQuality } from "../lib/options";
import { isDownloadable, sortEntries } from "../lib/playlist";
import type {
  OpenPlaylist,
  PlaylistContextValue,
  PlaylistSettings,
  PlaylistSource,
} from "./playlist-context";
import { useSettings } from "./settings-context";

/** Состояние одного открытого плейлиста: выбор, порядок, настройки скачивания. */
export function usePlaylistState(): PlaylistContextValue {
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
    const options: FormatOptions = preset
      ? { ...preset.options, maxHeight: snapQuality(preset.options.maxHeight) }
      : defaultOptions(settings.downloads);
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

  return {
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
}
