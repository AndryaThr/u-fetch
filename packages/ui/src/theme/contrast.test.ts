import { describe, expect, it } from "vitest";
import { resolveScheme, SCHEMES } from "./apply";
import { contrastIssues, contrastRatio } from "./contrast";

describe("contraste WCAG des schémas", () => {
  it("calcule les ratios", () => {
    expect(contrastRatio("#000000", "#ffffff")).toBeCloseTo(21, 5);
    expect(contrastRatio("#777777", "#ffffff")!).toBeCloseTo(4.48, 2);
    expect(contrastRatio("rouge", "#ffffff")).toBeUndefined();
    expect(contrastRatio("#fff", "#000000")).toBeUndefined();
  });

  it("chaque schéma intégré passe le seuil", () => {
    for (const id of SCHEMES) {
      expect(contrastIssues(resolveScheme(id), id), id).toEqual([]);
    }
  });

  it("signale les paires insuffisantes", () => {
    const scheme = resolveScheme("u-fetch-light");
    const weak = { ...scheme, "fg-muted": "#999999" };
    const issues = contrastIssues(weak, "u-fetch-light");
    expect(issues.some((i) => i.foreground === "fg-muted" && i.background === "bg")).toBe(true);
    expect(issues.every((i) => i.ratio < i.minimum)).toBe(true);
  });

  it("applique la grille AAA aux schémas haute visibilité", () => {
    const scheme = resolveScheme("high-contrast-dark");
    expect(contrastIssues(scheme, "high-contrast-dark")).toEqual([]);
    const weak = { ...scheme, border: "#333333" };
    expect(contrastIssues(weak, "high-contrast-dark").length).toBeGreaterThan(0);
  });
});
