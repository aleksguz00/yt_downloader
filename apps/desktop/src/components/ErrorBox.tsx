import { CircleAlert, RotateCcw } from "lucide-react";
import { useTranslation } from "react-i18next";

import { isErrorPayload } from "../lib/api";
import { useErrorText } from "../lib/useErrorText";
import styles from "./ErrorBox.module.css";

/**
 * Ошибка команды Rust: понятный текст, исходное сообщение — в «Подробнее», «Повторить».
 * `text` — свой текст вместо общего (когда на этом экране можно объяснить точнее).
 */
export function ErrorBox({
  error,
  onRetry,
  text,
}: {
  error: unknown;
  onRetry?: () => void;
  text?: string;
}) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  return (
    <div className={styles.error} role="alert">
      <CircleAlert size={18} />
      <div className={styles.text}>
        <div>{text ?? errorText(error)}</div>
        {isErrorPayload(error) && (
          <details>
            <summary>{t("errors.details")}</summary>
            <pre>{error.message}</pre>
          </details>
        )}
      </div>
      {onRetry && (
        <button type="button" onClick={onRetry}>
          <RotateCcw size={16} /> {t("common.retry")}
        </button>
      )}
    </div>
  );
}
