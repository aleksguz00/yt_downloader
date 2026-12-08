import type { Language } from "@ytd/shared";

export type UiLanguage = "ru" | "en";

/** Язык интерфейса: явный выбор пользователя или язык системы (русский/английский). */
export function resolveLanguage(setting: Language, systemLanguage: string): UiLanguage {
  if (setting !== "system") return setting;
  return systemLanguage.toLowerCase().startsWith("ru") ? "ru" : "en";
}
