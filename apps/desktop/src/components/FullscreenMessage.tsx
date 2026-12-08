import { useTranslation } from "react-i18next";

import styles from "./FullscreenMessage.module.css";

/** Экран загрузки или фатальной ошибки при старте. */
export function FullscreenMessage({ title, details }: { title: string; details?: string }) {
  const { t } = useTranslation();
  return (
    <div className={styles.root}>
      <p className={styles.title}>{title}</p>
      {details && (
        <details className={styles.details}>
          <summary>{t("errors.details")}</summary>
          <pre>{details}</pre>
        </details>
      )}
    </div>
  );
}
