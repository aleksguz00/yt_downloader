import type { ToolSource, ToolStatus, UpdateChannel } from "@ytd/shared";
import { FolderOpen, RefreshCw } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { InstallProgressBar } from "../components/InstallProgressBar";
import { PageHeader } from "../components/PageHeader";
import { api } from "../lib/api";
import { SOURCE_KEY, TOOL_NAME } from "../lib/deps";
import { formatBytes, formatRelative } from "../lib/format";
import { useErrorText } from "../lib/useErrorText";
import { useDeps } from "../state/deps-context";
import { useJobs } from "../state/jobs-context";
import { useSettings } from "../state/settings-context";
import styles from "./ComponentsPage.module.css";

const INTERVALS = [0, 6, 12, 24, 72, 168] as const;

export function ComponentsPage() {
  const { t, i18n } = useTranslation();
  const { settings, appInfo, updateSettings } = useSettings();
  const { overview, checking, checkUpdates } = useDeps();
  const errorText = useErrorText();
  const [error, setError] = useState<string | null>(null);
  const deps = settings.dependencies;

  const onCheck = () => {
    setError(null);
    checkUpdates().catch((e: unknown) => setError(errorText(e)));
  };

  return (
    <div className={styles.page}>
      <PageHeader title={t("components.title")} />
      <p className={styles.intro}>{t("components.intro")}</p>

      <div className={styles.toolbar}>
        <button type="button" onClick={onCheck} disabled={checking}>
          <RefreshCw size={16} className={checking ? styles.spin : undefined} />
          {checking ? t("components.checking") : t("components.checkNow")}
        </button>
        <span className={styles.muted}>
          {overview?.lastCheck
            ? t("components.lastCheck", { time: formatRelative(overview.lastCheck, i18n.language) })
            : t("components.neverChecked")}
        </span>
        <label className={styles.interval}>
          {t("components.interval")}
          <select
            value={deps.checkIntervalHours}
            onChange={(e) =>
              void updateSettings((s) => ({
                ...s,
                dependencies: { ...s.dependencies, checkIntervalHours: Number(e.target.value) },
              }))
            }
          >
            {INTERVALS.map((h) => (
              <option key={h} value={h}>
                {t(`components.intervals.h${h}`)}
              </option>
            ))}
          </select>
        </label>
      </div>
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}

      {overview ? (
        <div className={styles.tools}>
          {overview.tools.map((status) => (
            <ToolCard key={status.tool} status={status} />
          ))}
        </div>
      ) : (
        <p className={styles.muted}>{t("common.loading")}</p>
      )}

      <div className={styles.folder}>
        <span>{t("components.folder")}</span>
        <code className={styles.path}>{appInfo.binDir}</code>
        <button type="button" onClick={() => void api.openFolder("components")}>
          <FolderOpen size={16} /> {t("components.openFolder")}
        </button>
      </div>
    </div>
  );
}

function ToolCard({ status }: { status: ToolStatus }) {
  const { t, i18n } = useTranslation();
  const { settings, updateSettings } = useSettings();
  const { progress, busy, install, rollback } = useDeps();
  // Во время загрузок файлы компонентов заняты (на Windows их не заменить).
  const locked = useJobs().activeCount > 0;
  const errorText = useErrorText();
  const [actionError, setActionError] = useState<string | null>(null);
  const { tool } = status;
  const deps = settings.dependencies;
  const managed = status.source === "managed";
  const toolProgress = progress[tool];
  const working =
    busy[tool] === true || (toolProgress !== undefined && toolProgress.phase !== "done");

  const setSource = (source: ToolSource) =>
    void updateSettings((s) => ({
      ...s,
      dependencies: { ...s.dependencies, [SOURCE_KEY[tool]]: source },
    }));

  const act = (action: () => Promise<void>) => {
    setActionError(null);
    action().catch((e: unknown) => setActionError(errorText(e)));
  };

  // Для ffmpeg нет номеров версий: предлагаем обновиться, если вышла сборка новее установленной.
  const newerBuild =
    tool === "ffmpeg" && status.installed && status.latestVersion !== null
      ? status.latestVersion !== status.version
      : false;

  let badge: { text: string; tone: "ok" | "warn" | "bad" };
  if (!status.installed) {
    badge = {
      text: managed ? t("components.status.missing") : t("components.status.systemMissing"),
      tone: "bad",
    };
  } else if (status.updateAvailable) {
    badge = { text: t("components.status.update"), tone: "warn" };
  } else {
    badge = { text: t("components.status.ready"), tone: "ok" };
  }

  return (
    <section className={styles.card}>
      <header className={styles.cardHeader}>
        <h2>{TOOL_NAME[tool]}</h2>
        <span className={`${styles.badge} ${styles[badge.tone]}`}>{badge.text}</span>
      </header>
      <p className={styles.muted}>{t(`components.tools.${tool}`)}</p>

      <dl className={styles.details}>
        <dt>{t("components.source")}</dt>
        <dd>
          <div className={styles.segmented} role="radiogroup">
            {(["managed", "system"] as const).map((src) => {
              const unavailable = src === "system" && !status.systemPath && managed;
              return (
                <button
                  key={src}
                  type="button"
                  role="radio"
                  aria-checked={status.source === src}
                  className={status.source === src ? styles.segmentActive : undefined}
                  disabled={working || unavailable}
                  title={unavailable ? t("components.systemNotFound") : undefined}
                  onClick={() => setSource(src)}
                >
                  {t(src === "managed" ? "components.sourceManaged" : "components.sourceSystem")}
                </button>
              );
            })}
          </div>
          {!managed && <small className={styles.muted}>{t("components.systemHint")}</small>}
        </dd>

        {status.version && (
          <>
            <dt>{t("components.version")}</dt>
            <dd>
              {status.version}
              {tool === "ytDlp" && status.channel && managed && (
                <span className={styles.muted}>
                  {" "}
                  · {t(`components.channels.${status.channel}`)}
                </span>
              )}
            </dd>
          </>
        )}
        {managed && status.latestVersion && (status.updateAvailable || newerBuild) && (
          <>
            <dt>{t("components.latest")}</dt>
            <dd>{status.latestVersion}</dd>
          </>
        )}
        {status.path && (
          <>
            <dt>{t("components.path")}</dt>
            <dd>
              <code className={styles.path} title={status.path}>
                {status.path}
              </code>
            </dd>
          </>
        )}

        {tool === "ytDlp" && managed && (
          <>
            <dt>{t("components.channel")}</dt>
            <dd className={styles.row}>
              <select
                value={deps.ytdlpChannel}
                disabled={working}
                onChange={(e) =>
                  void updateSettings((s) => ({
                    ...s,
                    dependencies: {
                      ...s.dependencies,
                      ytdlpChannel: e.target.value as UpdateChannel,
                    },
                  }))
                }
              >
                <option value="stable">{t("components.channels.stable")}</option>
                <option value="nightly">{t("components.channels.nightly")}</option>
              </select>
              <label className={styles.checkbox}>
                <input
                  type="checkbox"
                  checked={deps.autoUpdateYtdlp}
                  onChange={(e) =>
                    void updateSettings((s) => ({
                      ...s,
                      dependencies: { ...s.dependencies, autoUpdateYtdlp: e.target.checked },
                    }))
                  }
                />
                {t("components.autoUpdate")}
              </label>
            </dd>
          </>
        )}
      </dl>

      {working && <InstallProgressBar progress={toolProgress} />}
      {(actionError ?? status.error) && (
        <p className={styles.error}>
          {actionError ?? status.error}
          {actionError && status.error && <small> — {status.error}</small>}
        </p>
      )}

      {managed && !working && locked && (
        <p className={styles.muted}>{t("components.lockedByDownloads")}</p>
      )}
      {managed && !working && (
        <div className={styles.actions}>
          {!status.installed && (
            <button
              type="button"
              data-variant="primary"
              disabled={locked}
              onClick={() => act(() => install(tool))}
            >
              {status.latestSize
                ? t("components.installSize", {
                    size: formatBytes(status.latestSize, i18n.language),
                  })
                : t("components.install")}
            </button>
          )}
          {status.installed && (status.updateAvailable || newerBuild) && (
            <button
              type="button"
              data-variant="primary"
              disabled={locked}
              onClick={() => act(() => install(tool))}
            >
              {t("components.update", { version: status.latestVersion })}
            </button>
          )}
          {status.installed && !status.updateAvailable && !newerBuild && (
            <button type="button" disabled={locked} onClick={() => act(() => install(tool))}>
              {t("components.reinstall")}
            </button>
          )}
          {status.previousVersion && (
            <button type="button" disabled={locked} onClick={() => act(() => rollback(tool))}>
              {t("components.rollback", { version: status.previousVersion })}
            </button>
          )}
        </div>
      )}
    </section>
  );
}
