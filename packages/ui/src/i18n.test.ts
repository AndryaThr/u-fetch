import { describe, expect, it } from "vitest";
import { LANGUAGES, createI18n, negotiate } from "./i18n";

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

  it("traduit l’édition des secrets d’équipe dans les trois langues", () => {
    for (const language of LANGUAGES) {
      const i18n = createI18n(language);
      for (const id of [
        "team-edit-values",
        "team-edit-hint",
        "team-save-secrets",
        "team-secret-value-label",
        "team-secrets-saved",
        "team-no-secret-variables",
        "team-remove-secret",
        "team-remove-secret-label",
        "team-remove-secret-title",
        "team-remove-secret-confirm",
        "team-secret-removed",
      ]) {
        expect(i18n.t(id)).not.toBe(id);
      }
      expect(i18n.t("team-secret-value-label", { name: "token" })).toContain("token");
      expect(i18n.t("team-secrets-saved", { environment: "Dev" })).toContain("Dev");
      expect(i18n.t("team-remove-secret-confirm", { name: "token", environment: "Dev" })).toContain(
        "token",
      );
      expect(i18n.t("team-secret-removed", { name: "token", environment: "Dev" })).toContain(
        "token",
      );
    }
  });
});
