import { useCallback } from "react";
import { useTranslation } from "react-i18next";

import { isErrorPayload } from "./api";

/** Переведённый текст ошибки команды Rust (по её коду; для yt-dlp — по причине). */
export function useErrorText(): (e: unknown) => string {
  const { t } = useTranslation();
  return useCallback(
    (e: unknown) => {
      if (!isErrorPayload(e)) return t("errors.unknown");
      if (e.code === "download" && e.downloadKind) return t(`downloadErrors.${e.downloadKind}`);
      return t(`errors.${e.code}`);
    },
    [t],
  );
}
