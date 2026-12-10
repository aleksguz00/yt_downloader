import type { DownloadErrorKind } from "@ytd/shared";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";

import { useSignedIn } from "../state/account-context";
import { isErrorPayload } from "./api";

/** Причины, текст которых с входом в аккаунт другой: «войдите» тут уже не поможет. */
const SIGNED_IN_TEXT = ["loginRequired", "ageRestricted", "playlistUnavailable"] as const;
type SignedInKind = (typeof SIGNED_IN_TEXT)[number];

function hasSignedInText(kind: DownloadErrorKind): kind is SignedInKind {
  return (SIGNED_IN_TEXT as readonly string[]).includes(kind);
}

/** Понятный текст причины ошибки yt-dlp (с учётом того, выполнен ли вход в аккаунт). */
export function useDownloadErrorText(): (kind: DownloadErrorKind) => string {
  const { t } = useTranslation();
  const signedIn = useSignedIn();
  return useCallback(
    (kind: DownloadErrorKind) =>
      signedIn && hasSignedInText(kind)
        ? t(`downloadErrorsSignedIn.${kind}`)
        : t(`downloadErrors.${kind}`),
    [t, signedIn],
  );
}

/** Переведённый текст ошибки команды Rust (по её коду; для yt-dlp — по причине). */
export function useErrorText(): (e: unknown) => string {
  const { t } = useTranslation();
  const downloadText = useDownloadErrorText();
  return useCallback(
    (e: unknown) => {
      if (!isErrorPayload(e)) return t("errors.unknown");
      if (e.code === "download" && e.downloadKind) return downloadText(e.downloadKind);
      return t(`errors.${e.code}`);
    },
    [t, downloadText],
  );
}
