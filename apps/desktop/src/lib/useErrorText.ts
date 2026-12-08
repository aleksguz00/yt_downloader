import { useCallback } from "react";
import { useTranslation } from "react-i18next";

import { isErrorPayload } from "./api";

/** Переведённый текст ошибки команды Rust (по её коду). */
export function useErrorText(): (e: unknown) => string {
  const { t } = useTranslation();
  return useCallback(
    (e: unknown) => (isErrorPayload(e) ? t(`errors.${e.code}`) : t("errors.unknown")),
    [t],
  );
}
