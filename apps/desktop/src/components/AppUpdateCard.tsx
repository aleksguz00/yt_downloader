import { CircleArrowUp } from "lucide-react";
import { useTranslation } from "react-i18next";

import { formatBytes } from "../lib/format";
import { useAppUpdate } from "../state/app-update-context";
import { useJobs } from "../state/jobs-context";
import styles from "./AppUpdateCard.module.css";
import { ProgressBar } from "./ProgressBar";

/** Карточка в боковом меню: вышла новая версия приложения (UPD-6). */
export function AppUpdateCard() {
  const { t, i18n } = useTranslation();
  const { update, installing, progress, error, install } = useAppUpdate();
  const { activeCount } = useJobs();
  if (!update) return null;

  // Обновление перезапускает приложение — во время загрузок нельзя.
  const locked = update.canInstall && activeCount > 0;
  const label = update.canInstall ? t("appUpdate.install") : t("appUpdate.download");
  const title = t("appUpdate.available", { version: update.version });

  return (
    <div className={styles.card}>
      <div className={styles.head}>
        <CircleArrowUp size={18} className={styles.icon} />
        <span className={styles.text}>{title}</span>
      </div>
      {installing ? (
        <div className={styles.text}>
          <ProgressBar
            value={progress?.total ? progress.downloaded / progress.total : null}
            label={
              progress ? formatBytes(progress.downloaded, i18n.language) : t("appUpdate.installing")
            }
          />
        </div>
      ) : (
        <button
          type="button"
          data-variant="primary"
          className={styles.button}
          disabled={locked}
          title={locked ? t("appUpdate.waitDownloads") : title}
          aria-label={`${title}: ${label}`}
          onClick={() => void install()}
        >
          <CircleArrowUp size={16} className={styles.buttonIcon} />
          <span className={styles.text}>{label}</span>
        </button>
      )}
      {error && <p className={`${styles.error} ${styles.text}`}>{error}</p>}
    </div>
  );
}
