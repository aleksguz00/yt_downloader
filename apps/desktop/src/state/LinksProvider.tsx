import type { FormatOptions } from "@ytd/shared";
import { type ReactNode, useCallback, useRef, useState } from "react";

import { probeCached } from "../lib/cache";
import { videoOptions } from "../lib/options";
import { type LinksDraft, LinksContext } from "./links-context";
import { usePlaylist } from "./playlist-context";
import { useSettings } from "./settings-context";

const EMPTY: LinksDraft = { url: "", probe: { state: "idle" }, dir: null, name: "" };

export function LinksProvider({ children }: { children: ReactNode }) {
  const { settings } = useSettings();
  const playlist = usePlaylist();
  const [draft, setDraft] = useState<LinksDraft>(EMPTY);
  // Ответ на старый запрос (ссылку уже сменили) не должен перетереть новый.
  const requestId = useRef(0);
  const defaults = settings.downloads;

  const show = useCallback(
    (url: string) => {
      const trimmed = url.trim();
      if (!trimmed) return;
      const id = ++requestId.current;
      setDraft({ ...EMPTY, url: trimmed, probe: { state: "loading" } });
      probeCached(trimmed)
        .then((link) => {
          if (id !== requestId.current) return;
          // Плейлист открывается своим видом; поле ссылки освобождается для следующей.
          if (link.kind === "playlist") {
            setDraft(EMPTY);
            playlist.open(link, { kind: "links" });
            return;
          }
          const options = videoOptions(link, defaults);
          setDraft((d) => ({ ...d, probe: { state: "ready", info: link, options } }));
        })
        .catch((error: unknown) => {
          if (id !== requestId.current) return;
          setDraft((d) => ({ ...d, probe: { state: "error", error } }));
        });
    },
    [defaults, playlist],
  );

  const value = {
    draft,
    show,
    setUrl: (url: string) => setDraft((d) => ({ ...d, url })),
    setOptions: (patch: Partial<FormatOptions>) =>
      setDraft((d) =>
        d.probe.state === "ready"
          ? { ...d, probe: { ...d.probe, options: { ...d.probe.options, ...patch } } }
          : d,
      ),
    setDir: (dir: string | null) => setDraft((d) => ({ ...d, dir })),
    setName: (name: string) => setDraft((d) => ({ ...d, name })),
    reset: () => {
      requestId.current++;
      setDraft(EMPTY);
    },
  };
  return <LinksContext.Provider value={value}>{children}</LinksContext.Provider>;
}
