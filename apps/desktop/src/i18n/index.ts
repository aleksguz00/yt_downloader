import i18n from "i18next";
import { initReactI18next } from "react-i18next";

import { resolveLanguage } from "./locale";
import en from "./locales/en.json";
import ru from "./locales/ru.json";

// Типизация ключей: t("settings.title") проверяется компилятором,
// опечатка в ключе — ошибка сборки, а не пустая строка в интерфейсе.
declare module "i18next" {
  interface CustomTypeOptions {
    resources: { translation: typeof ru };
  }
}

void i18n.use(initReactI18next).init({
  resources: {
    ru: { translation: ru },
    en: { translation: en },
  },
  lng: resolveLanguage("system", navigator.language),
  fallbackLng: "en",
  interpolation: { escapeValue: false }, // React сам экранирует
});

export default i18n;
