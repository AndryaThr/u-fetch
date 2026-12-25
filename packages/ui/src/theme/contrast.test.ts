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

  // Les palettes reprises d'ailleurs gardent leurs couleurs ; les nôtres restent
  // lisibles sur une ligne survolée ou choisie de l'arbre.
  it("nos schémas gardent les couleurs de l'arbre lisibles sur chaque fond", () => {
    for (const id of SCHEMES.filter((name) => /^(u-fetch|high-contrast)-/.test(name))) {
      const scheme = resolveScheme(id);
      const weak = Object.keys(scheme)
        .filter((key) => /^(method|status|git)\.|^(accent|danger|warning|success)$/.test(key))
        .flatMap((key) =>
          ["bg-subtle", "bg-hover", "bg-selected"]
            .filter((bg) => contrastRatio(scheme[key], scheme[bg])! < 4.5)
            .map((bg) => `${key} / ${bg}`),
        );
      expect(weak, id).toEqual([]);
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
