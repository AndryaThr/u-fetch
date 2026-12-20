import { describe, expect, it } from "vitest";
import { createI18n, negotiate } from "./i18n";

describe("i18n", () => {
  it("négocie la langue", () => {
    expect(negotiate(["fr-FR"])).toBe("fr");
    expect(negotiate(["de-DE", "es"])).toBe("es");
    expect(negotiate(["de-DE"])).toBe("en");
  });

  it("traduit une erreur du cœur à partir de son code", () => {
    const i18n = createI18n("fr");
    expect(i18n.error({ code: "nope", args: {} })).toBe("Erreur inattendue (nope).");
    i18n.setLanguage("es");
    expect(i18n.error({ code: "nope", args: {} })).toBe("Error inesperado (nope).");
  });
});
