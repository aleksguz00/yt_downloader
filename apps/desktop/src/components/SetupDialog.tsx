import type { Tool } from "@ytd/shared";
import { PackageOpen } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { SOURCE_KEY, TOOL_NAME } from "../lib/deps";
import { formatBytes } from "../lib/format";
import { useErrorText } from "../lib/useErrorText";
import { isMissingManaged, useDeps } from "../state/deps-context";
import { useSettings } from "../state/settings-context";
import { InstallProgressBar } from "./InstallProgressBar";
import styles from "./SetupDialog.module.css";

/**
 * Первый запуск (UPD-1): предлагает скачать недостающие компоненты
 * или использовать уже установленные в системе.
 */
export function SetupDialog() {
  const { t, i18n } = useTranslation();
  const { updateSettings } = useSettings();
  const { overview, progress, busy, setupDismissed, dismissSetup, installMissing } = useDeps();
  const errorText = useErrorText();
  const [error, setError] = useState<string | null>(null);
  // Список фиксируется на время установки, чтобы готовые пункты не исчезали из диалога.
  const [installing, setInstalling] = useState<Tool[] | null>(null);

  const missing = overview?.tools.filter(isMissingManaged) ?? [];
  if (setupDismissed || !overview || (missing.length === 0 && !installing)) return null;

  const shown = installing ? overview.tools.filter((s) => installing.includes(s.tool)) : missing;
  const sizes = missing.map((s) => s.latestSize);
  const totalSize = sizes.every((s) => s !== null)
    ? sizes.reduce<number>((a, b) => a + (b ?? 0), 0)
    : null;
  const withSystem = missing.filter((s) => s.systemPath !== null);

  const download = () => {
    setError(null);
    setInstalling(missing.map((s) => s.tool));
    installMissing()
      .then(() => setInstalling(null))
      .catch((e: unknown) => {
        setInstalling(null);
        setError(errorText(e));
      });
  };

  const useSystem = () =>
    void updateSettings((s) => ({
      ...s,
      dependencies: {
        ...s.dependencies,
        ...Object.fromEntries(withSystem.map((st) => [SOURCE_KEY[st.tool], "system"])),
      },
    }));

  return (
    <div className={styles.overlay}>
      <div className={styles.dialog} role="dialog" aria-modal="true" aria-labelledby="setup-title">
        <PackageOpen size={36} strokeWidth={1.5} className={styles.icon} />
        <h2 id="setup-title">{t("setup.title")}</h2>
        <p className={styles.text}>{t("setup.text")}</p>

        <ul className={styles.list}>
          {shown.map((s) => (
            <li key={s.tool}>
              <div className={styles.item}>
                <strong>{TOOL_NAME[s.tool]}</strong>
                <span className={styles.muted}>
                  {s.installed
                    ? t("components.phase.done")
                    : s.latestSize
                      ? formatBytes(s.latestSize, i18n.language)
                      : ""}
                </span>
              </div>
              <span className={styles.muted}>{t(`components.tools.${s.tool}`)}</span>
              {installing &&
                !s.installed &&
                (busy[s.tool] && progress[s.tool] ? (
                  <InstallProgressBar progress={progress[s.tool]} />
                ) : (
                  <span className={styles.muted}>{t("setup.waiting")}</span>
                ))}
            </li>
          ))}
        </ul>

        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}

        {!installing && (
          <div className={styles.actions}>
            <button type="button" data-variant="primary" onClick={download}>
              {error
                ? t("setup.retry")
                : totalSize
                  ? t("setup.downloadSize", { size: formatBytes(totalSize, i18n.language) })
                  : t("setup.download")}
            </button>
            {withSystem.length > 0 && (
              <button type="button" onClick={useSystem}>
                {t("setup.useSystem", {
                  tools: withSystem.map((s) => TOOL_NAME[s.tool]).join(", "),
                })}
              </button>
            )}
            <button type="button" onClick={dismissSetup}>
              {t("setup.later")}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
