import { describe, expect, it } from "vitest";

import { resolveLanguage } from "./locale";
import en from "./locales/en.json";
import ru from "./locales/ru.json";

function keys(obj: object, prefix = ""): string[] {
  return Object.entries(obj).flatMap(([k, v]) =>
    typeof v === "object" && v !== null ? keys(v as object, `${prefix}${k}.`) : [`${prefix}${k}`],
  );
}

describe("locales", () => {
  it("ru and en have the same keys", () => {
    expect(keys(en).sort()).toEqual(keys(ru).sort());
  });

  it("no empty translations", () => {
    for (const locale of [ru, en]) {
      for (const key of keys(locale)) {
        const value = key
          .split(".")
          .reduce<unknown>((o, k) => (o as Record<string, unknown>)[k], locale);
        expect(value, key).not.toBe("");
      }
    }
  });
});

describe("resolveLanguage", () => {
  it("uses explicit choice", () => {
    expect(resolveLanguage("en", "ru-RU")).toBe("en");
    expect(resolveLanguage("ru", "en-US")).toBe("ru");
  });

  it("follows system language, falling back to English", () => {
    expect(resolveLanguage("system", "ru-RU")).toBe("ru");
    expect(resolveLanguage("system", "RU")).toBe("ru");
    expect(resolveLanguage("system", "de-DE")).toBe("en");
  });
});
