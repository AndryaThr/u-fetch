import { describe, expect, it } from "vitest";
import schema from "../../../../schemas/settings.schema.json?raw";
import { createI18n, LANGUAGES } from "../i18n";
import { fields, labelId } from "./settings";

describe("champs générés depuis le schéma", () => {
  it("couvrent chaque type de widget", () => {
    const all = fields(schema);
    const kind = (path: string) => all.find((f) => f.path === path)?.kind;
    expect(kind("general.language")).toBe("enum");
    expect(kind("general.confirmations.deleteItem")).toBe("boolean");
    expect(kind("requestDefaults.timeoutMs")).toBe("integer");
    expect(kind("fonts.ui.lineHeight")).toBe("number");
    expect(kind("requestDefaults.userAgent")).toBe("string");
    expect(kind("requestDefaults.defaultHeaders")).toBe("list");
    expect(all.find((f) => f.path === "assistant.provider")?.options).toEqual([
      "openai",
      "anthropic",
      "ollama",
      "compatible",
    ]);
    expect(all.find((f) => f.path === "general.theme")?.options).toEqual([
      "system",
      "light",
      "dark",
    ]);
  });

  it("ont un libellé et une aide dans chaque langue", () => {
    for (const language of LANGUAGES) {
      const { t } = createI18n(language);
      for (const { path, category } of fields(schema)) {
        const id = labelId(path);
        expect(t(id), `${language} ${id}`).not.toBe(id);
        expect(t(`${id}-help`), `${language} ${id}-help`).not.toBe(`${id}-help`);
        expect(t(`settings-category-${category}`)).not.toBe(`settings-category-${category}`);
      }
    }
  });
});
