import { open } from "@tauri-apps/plugin-dialog";
import type {
  AudioFormat,
  CodecPreference,
  Container,
  DownloadMode,
  FileExistsPolicy,
  Language,
  Settings,
  Theme,
} from "@ytd/shared";
import { FolderOpen, RefreshCw, RotateCcw } from "lucide-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

import { PageHeader } from "../components/PageHeader";
import { Segmented } from "../components/Segmented";
import { api, describeError, isErrorPayload } from "../lib/api";
import { log } from "../lib/logger";
import {
  AUDIO_FORMAT_LABEL,
  AUDIO_FORMATS,
  CODECS,
  CONTAINERS,
  QUALITY_OPTIONS,
} from "../lib/options";
import { useAppUpdate } from "../state/app-update-context";
import { useSettings } from "../state/settings-context";
import styles from "./SettingsPage.module.css";

const PARALLEL_OPTIONS = [1, 2, 3, 4, 5, 6, 7, 8] as const;

export function SettingsPage() {
  const { t } = useTranslation();
  const { settings, appInfo, updateSettings } = useSettings();
  const [error, setError] = useState<string | null>(null);
  const downloads = settings.downloads;

  const save = (change: (s: Settings) => Settings) => {
    setError(null);
    updateSettings(change).catch((e: unknown) => {
      const reason = isErrorPayload(e) ? t(`errors.${e.code}`) : t("errors.unknown");
      setError(`${t("settings.saveError")}: ${reason}`);
    });
  };

  const setDownloads = (patch: Partial<Settings["downloads"]>) =>
    save((s) => ({ ...s, downloads: { ...s.downloads, ...patch } }));

  const chooseDir = async () => {
    const dir = await open({
      directory: true,
      multiple: false,
      title: t("settings.chooseDirTitle"),
      defaultPath: downloads.defaultDir ?? appInfo.systemDownloadsDir,
    });
    if (typeof dir === "string") setDownloads({ defaultDir: dir });
  };

  const openFolder = (kind: "downloads" | "logs") =>
    api.openFolder(kind).catch((e: unknown) => {
      log("error", `open folder failed: ${describeError(e)}`);
      setError(describeError(e));
    });

  return (
    <div className={styles.page}>
      <PageHeader title={t("settings.title")} />
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}

      <div className={styles.sections}>
        <Section title={t("settings.appearance")} area="appearance">
          <Row label={t("settings.language")}>
            <select
              value={settings.language}
              onChange={(e) => save((s) => ({ ...s, language: e.target.value as Language }))}
            >
              <option value="system">{t("settings.languageSystem")}</option>
              <option value="ru">Русский</option>
              <option value="en">English</option>
            </select>
          </Row>
          <Row label={t("settings.theme")}>
            <Segmented<Theme>
              value={settings.theme}
              options={[
                ["system", t("settings.themeSystem")],
                ["light", t("settings.themeLight")],
                ["dark", t("settings.themeDark")],
              ]}
              onChange={(theme) => save((s) => ({ ...s, theme }))}
            />
          </Row>
        </Section>

        <Section title={t("settings.downloads")} area="downloads">
          <Row label={t("settings.defaultDir")} hint={t("settings.defaultDirHint")}>
            <div className={styles.dirRow}>
              <code
                className={styles.path}
                title={downloads.defaultDir ?? appInfo.systemDownloadsDir}
              >
                {downloads.defaultDir ?? appInfo.systemDownloadsDir}
              </code>
              {downloads.defaultDir === null && (
                <span className={styles.badge}>{t("settings.systemDownloadsBadge")}</span>
              )}
            </div>
            <div className={styles.buttons}>
              <button type="button" onClick={() => void chooseDir()}>
                {t("settings.chooseDir")}
              </button>
              <button type="button" onClick={() => void openFolder("downloads")}>
                <FolderOpen size={16} /> {t("settings.openDir")}
              </button>
              {downloads.defaultDir !== null && (
                <button type="button" onClick={() => setDownloads({ defaultDir: null })}>
                  <RotateCcw size={16} /> {t("settings.resetDir")}
                </button>
              )}
            </div>
          </Row>

          <Row label={t("settings.mode")}>
            <select
              value={downloads.mode}
              onChange={(e) => setDownloads({ mode: e.target.value as DownloadMode })}
            >
              <option value="videoAudio">{t("settings.modeVideoAudio")}</option>
              <option value="audioOnly">{t("settings.modeAudioOnly")}</option>
              <option value="videoOnly">{t("settings.modeVideoOnly")}</option>
            </select>
          </Row>

          <Row label={t("settings.quality")} hint={t("settings.qualityHint")}>
            <select
              value={downloads.maxHeight ?? "best"}
              onChange={(e) =>
                setDownloads({
                  maxHeight: e.target.value === "best" ? null : Number(e.target.value),
                })
              }
            >
              {QUALITY_OPTIONS.map((h) => (
                <option key={h ?? "best"} value={h ?? "best"}>
                  {h === null ? t("settings.qualityBest") : `${h}p`}
                </option>
              ))}
            </select>
          </Row>

          <Row label={t("settings.container")}>
            <select
              value={downloads.container}
              onChange={(e) => setDownloads({ container: e.target.value as Container })}
            >
              {CONTAINERS.map((c) => (
                <option key={c} value={c}>
                  {c.toUpperCase()}
                </option>
              ))}
            </select>
          </Row>

          <Row label={t("settings.codec")} hint={t(`format.codecHint.${downloads.codec}`)}>
            <select
              value={downloads.codec}
              onChange={(e) => setDownloads({ codec: e.target.value as CodecPreference })}
            >
              {CODECS.map((c) => (
                <option key={c} value={c}>
                  {t(`format.codec.${c}`)}
                </option>
              ))}
            </select>
          </Row>

          <Row label={t("settings.audioFormat")}>
            <select
              value={downloads.audioFormat}
              onChange={(e) => setDownloads({ audioFormat: e.target.value as AudioFormat })}
            >
              {AUDIO_FORMATS.map((f) => (
                <option key={f} value={f}>
                  {AUDIO_FORMAT_LABEL[f]}
                </option>
              ))}
            </select>
          </Row>

          <Row label={t("settings.onFileExists")}>
            <select
              value={downloads.onFileExists}
              onChange={(e) => setDownloads({ onFileExists: e.target.value as FileExistsPolicy })}
            >
              <option value="rename">{t("settings.onFileExistsRename")}</option>
              <option value="overwrite">{t("settings.onFileExistsOverwrite")}</option>
              <option value="skip">{t("settings.onFileExistsSkip")}</option>
            </select>
          </Row>

          <Row label={t("settings.maxParallel")}>
            <select
              value={downloads.maxParallel}
              onChange={(e) => setDownloads({ maxParallel: Number(e.target.value) })}
            >
              {PARALLEL_OPTIONS.map((n) => (
                <option key={n} value={n}>
                  {n}
                </option>
              ))}
            </select>
          </Row>

          <Row label={t("settings.notifications")} hint={t("settings.notificationsHint")}>
            <label className={styles.checkbox}>
              <input
                type="checkbox"
                checked={settings.notifications}
                onChange={(e) => save((s) => ({ ...s, notifications: e.target.checked }))}
              />
              {t("settings.notificationsOn")}
            </label>
          </Row>
        </Section>

        <Section title={t("settings.about")} area="about">
          <Row label={t("settings.version")}>
            <AppVersion version={appInfo.version} />
            <label className={styles.checkbox}>
              <input
                type="checkbox"
                checked={settings.checkAppUpdates}
                onChange={(e) => save((s) => ({ ...s, checkAppUpdates: e.target.checked }))}
              />
              {t("appUpdate.autoCheck")}
            </label>
          </Row>
          <Row label={t("settings.platform")}>
            {appInfo.os} · {appInfo.arch}
          </Row>
          <Row label={t("settings.configDir")}>
            <code className={styles.path}>{appInfo.configDir}</code>
          </Row>
          <Row label={t("settings.logDir")}>
            <code className={styles.path}>{appInfo.logDir}</code>
            <div className={styles.buttons}>
              <button type="button" onClick={() => void openFolder("logs")}>
                <FolderOpen size={16} /> {t("settings.openLogs")}
              </button>
            </div>
          </Row>
        </Section>
      </div>
    </div>
  );
}

function Section({
  title,
  area,
  children,
}: {
  title: string;
  /** Место в двухколоночной раскладке широкого окна (grid-area). */
  area: "appearance" | "downloads" | "about";
  children: ReactNode;
}) {
  return (
    <section className={styles.section} style={{ gridArea: area }}>
      <h2 className={styles.sectionTitle}>{title}</h2>
      <div className={styles.card}>{children}</div>
    </section>
  );
}

function Row({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className={styles.row}>
      <div className={styles.label}>
        <span>{label}</span>
        {hint && <small>{hint}</small>}
      </div>
      <div className={styles.control}>{children}</div>
    </div>
  );
}

/** Версия + «Проверить обновления» (UPD-6). Само обновление — в карточке бокового меню. */
function AppVersion({ version }: { version: string }) {
  const { t } = useTranslation();
  const { update, checking, error, check } = useAppUpdate();
  const [checked, setChecked] = useState(false);

  const onCheck = () => {
    setChecked(false);
    check()
      .then(() => setChecked(true))
      .catch(() => undefined); // текст ошибки — в error
  };

  let status: string | null = null;
  if (update) status = t("appUpdate.available", { version: update.version });
  else if (checked) status = t("appUpdate.upToDate");

  return (
    <div className={styles.versionRow}>
      <span>{version}</span>
      <button type="button" onClick={onCheck} disabled={checking}>
        <RefreshCw size={16} className={checking ? styles.spin : undefined} />
        {checking ? t("appUpdate.checking") : t("appUpdate.checkNow")}
      </button>
      {status && <span className={styles.muted}>{status}</span>}
      {error && <span className={styles.errorText}>{error}</span>}
    </div>
  );
}
