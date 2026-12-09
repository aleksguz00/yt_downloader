import type { DepsOverview, InstallProgress, Tool } from "@ytd/shared";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";

import { api, describeError, events } from "../lib/api";
import { log } from "../lib/logger";
import { DepsContext, needsAttention } from "./deps-context";
import { useSettings } from "./settings-context";

type ToolFlags = Partial<Record<Tool, boolean>>;
type ToolProgress = Partial<Record<Tool, InstallProgress>>;

function without<T>(map: Partial<Record<Tool, T>>, tools: Tool[]): Partial<Record<Tool, T>> {
  const next = { ...map };
  for (const t of tools) delete next[t];
  return next;
}

/** Состояние компонентов (yt-dlp, ffmpeg, Deno): загрузка, события из Rust, действия. */
export function DepsProvider({ children }: { children: ReactNode }) {
  const { settings } = useSettings();
  const [overview, setOverview] = useState<DepsOverview | null>(null);
  const [progress, setProgress] = useState<ToolProgress>({});
  const [busy, setBusy] = useState<ToolFlags>({});
  const [checking, setChecking] = useState(false);
  const [setupDismissed, setSetupDismissed] = useState(false);

  // При запуске — просто текущее состояние (проверку обновлений делает фоновая задача в Rust).
  // При смене источника или канала — сразу узнаём последние версии для новых настроек,
  // иначе, например, после перехода на nightly кнопка «Обновить» появилась бы только
  // при следующей плановой проверке.
  const depsKey = JSON.stringify(settings.dependencies);
  const firstLoad = useRef(true);
  useEffect(() => {
    const request = firstLoad.current ? api.depsOverview() : api.depsCheckUpdates();
    firstLoad.current = false;
    request
      .then(setOverview)
      .catch((e: unknown) => log("error", `deps overview failed: ${describeError(e)}`));
  }, [depsKey]);

  useEffect(() => {
    const subscriptions = [
      events.onDepsProgress((p) => setProgress((prev) => ({ ...prev, [p.tool]: p }))),
      events.onDepsChanged((o) => {
        setOverview(o);
        // Фоновое автообновление закончилось — убираем его прогресс.
        setProgress((prev) => {
          const done = (Object.keys(prev) as Tool[]).filter((t) => prev[t]?.phase === "done");
          return without(prev, done);
        });
      }),
    ];
    return () => {
      for (const s of subscriptions) void s.then((unlisten) => unlisten());
    };
  }, []);

  const runFor = useCallback(async (tools: Tool[], action: () => Promise<DepsOverview>) => {
    setBusy((prev) => ({ ...prev, ...Object.fromEntries(tools.map((t) => [t, true])) }));
    try {
      setOverview(await action());
    } finally {
      setBusy((prev) => without(prev, tools));
      setProgress((prev) => without(prev, tools));
    }
  }, []);

  const install = useCallback(
    (tool: Tool) => runFor([tool], () => api.depsInstall(tool)),
    [runFor],
  );
  const rollback = useCallback(
    (tool: Tool) => runFor([tool], () => api.depsRollback(tool)),
    [runFor],
  );
  const installMissing = useCallback(async () => {
    const missing = (overview?.tools ?? [])
      .filter((t) => t.source === "managed" && !t.installed)
      .map((t) => t.tool);
    try {
      await runFor(missing, () => api.depsInstallMissing());
    } catch (e) {
      // Часть компонентов могла установиться — показываем актуальное состояние.
      setOverview(await api.depsOverview());
      throw e;
    }
  }, [overview, runFor]);

  const checkUpdates = useCallback(async () => {
    setChecking(true);
    try {
      const fresh = await api.depsCheckUpdates();
      setOverview(fresh);
      return fresh;
    } finally {
      setChecking(false);
    }
  }, []);

  const value = {
    overview,
    progress,
    busy,
    checking,
    needsAttention: overview?.tools.some(needsAttention) ?? false,
    setupDismissed,
    dismissSetup: () => setSetupDismissed(true),
    checkUpdates,
    install,
    installMissing,
    rollback,
  };
  return <DepsContext.Provider value={value}>{children}</DepsContext.Provider>;
}
