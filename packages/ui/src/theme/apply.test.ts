import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import {
  applyScheme,
  createTheme,
  parseScheme,
  resolveScheme,
  SCHEMES,
  type ThemeSettings,
} from "./apply";

describe("schémas de couleurs", () => {
  it("lit le format YAML des schémas", () => {
    const raw = parseScheme(
      '# commentaire\nname: Mon thème\nextends: u-fetch-dark\ncolors:\n  accent: "#7c5cff"\n  method.get: "#3fb950"\nsyntax:\n  string: "#a5d6ff"\n',
    );
    expect(raw).toEqual({
      name: "Mon thème",
      extends: "u-fetch-dark",
      colors: { accent: "#7c5cff", "method.get": "#3fb950", "syntax.string": "#a5d6ff" },
    });
  });

  it("résout extends et détecte les cycles", () => {
    const files: Record<string, string> = {
      base: 'colors:\n  bg: "#000000"\n  fg: "#ffffff"\n',
      child: 'extends: base\ncolors:\n  fg: "#eeeeee"\n',
      a: "extends: b\n",
      b: "extends: a\n",
    };
    expect(resolveScheme("child", (id) => files[id])).toEqual({ bg: "#000000", fg: "#eeeeee" });
    expect(() => resolveScheme("a", (id) => files[id])).toThrow(
      expect.objectContaining({ code: "theme-extends-cycle" }),
    );
  });

  it("chaque schéma intégré définit tous les jetons", () => {
    expect(SCHEMES).toEqual([
      "github-dark",
      "github-light",
      "high-contrast-dark",
      "high-contrast-light",
      "u-fetch-dark",
      "u-fetch-light",
    ]);
    const tokens = Object.keys(resolveScheme("u-fetch-light")).sort();
    expect(tokens.length).toBeGreaterThan(50);
    for (const id of SCHEMES) expect(Object.keys(resolveScheme(id)).sort(), id).toEqual(tokens);
  });

  it("écrit les variables CSS et applique l'accent choisi", () => {
    const root = document.createElement("div");
    applyScheme(
      root,
      { bg: "#111111", "method.get": "#00ff00", "syntax.string": "#abcdef" },
      "#123456",
    );
    expect(root.style.getPropertyValue("--uf-color-bg")).toBe("#111111");
    expect(root.style.getPropertyValue("--uf-color-method-get")).toBe("#00ff00");
    expect(root.style.getPropertyValue("--uf-syntax-string")).toBe("#abcdef");
    expect(root.style.getPropertyValue("--uf-color-accent")).toBe("#123456");
  });

  it("change de mode et de schéma à chaud", () => {
    const root = document.createElement("div");
    const [settings, setSettings] = createSignal<ThemeSettings>({ theme: "light" });
    createRoot(() => createTheme(root, settings));
    const bg = () => root.style.getPropertyValue("--uf-color-bg");
    expect(root.dataset.mode).toBe("light");
    expect(bg()).toBe(resolveScheme("u-fetch-light").bg);
    setSettings({ theme: "dark", colorScheme: { dark: "github-dark" } });
    expect(root.dataset.mode).toBe("dark");
    expect(bg()).toBe("#0d1117");
    setSettings({ theme: "dark", colorScheme: { dark: "inconnu" } });
    expect(bg()).toBe(resolveScheme("u-fetch-dark").bg);
  });
});
