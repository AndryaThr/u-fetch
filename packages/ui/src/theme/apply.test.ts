import { createSignal } from "../reactive";
import { describe, expect, it } from "vitest";
import {
  applyScheme,
  createTheme,
  cuesOf,
  findScheme,
  parseScheme,
  resolveScheme,
  SCHEMES,
  schemeOfFile,
  themeCues,
  type Scheme,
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
    // Chaque schéma a ses deux versions.
    const schemes = new Set(SCHEMES.map((id) => schemeOfFile(id).scheme));
    expect(schemes.size).toBeGreaterThan(20);
    expect(SCHEMES).toEqual(
      [...schemes].flatMap((scheme) => [`${scheme}-dark`, `${scheme}-light`]).sort(),
    );
    const tokens = Object.keys(resolveScheme("u-fetch-light")).sort();
    expect(tokens.length).toBeGreaterThan(50);
    for (const id of SCHEMES) {
      const keys = Object.keys(resolveScheme(id))
        .filter((key) => !key.startsWith("@"))
        .sort();
      expect(keys, id).toEqual(tokens);
    }
  });

  it("lit les formes et libellés des variantes daltonisme", () => {
    const raw = parseScheme(
      'name: CB\ncolors:\n  bg: "#000000"\nshapes:\n  method.get: "●"\nlabels:\n  method.get: GET\n',
    );
    expect(raw.colors["@shape.method.get"]).toBe("●");
    expect(raw.colors["@label.method.get"]).toBe("GET");
    const scheme = resolveScheme("u-fetch-cb-dark");
    expect(cuesOf(scheme).shapes["method.get"]).toBe("●");
    expect(cuesOf(scheme).labels["status.5xx"]).toBe("5xx");
    expect(scheme["@shape.method.get"]).toBe("●");
  });

  it("applique un schéma personnalisé et ses formes", () => {
    const root = document.createElement("div");
    const [settings, setSettings] = createSignal<ThemeSettings>({ theme: "dark" });
    const [custom, setCustom] = createSignal<Record<string, Scheme>>({});
    createTheme(root, settings, custom);
    setSettings({ theme: "dark", colorScheme: "mon-theme" });
    expect(root.style.getPropertyValue("--uf-color-bg")).toBe(resolveScheme("u-fetch-dark").bg);
    setCustom({
      "mon-theme": {
        bg: "#010203",
        fg: "#fefefe",
        "method.get": "#00ff00",
        "@shape.method.get": "●",
      },
    });
    expect(root.style.getPropertyValue("--uf-color-bg")).toBe("#010203");
    expect(root.style.getPropertyValue("--uf-color-method-get")).toBe("#00ff00");
    expect(themeCues().shapes["method.get"]).toBe("●");
    expect(root.style.getPropertyValue("--uf-shape-method-get")).toBe("");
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
    createTheme(root, settings);
    const bg = () => root.style.getPropertyValue("--uf-color-bg");
    expect(root.dataset.mode).toBe("light");
    expect(bg()).toBe(resolveScheme("u-fetch-light").bg);
    setSettings({ theme: "dark", colorScheme: "github" });
    expect(root.dataset.mode).toBe("dark");
    expect(bg()).toBe("#0d1117");
    setSettings({ theme: "light", colorScheme: "github" });
    expect(bg()).toBe("#ffffff");
    setSettings({ theme: "dark", colorScheme: "inconnu" });
    expect(bg()).toBe(resolveScheme("u-fetch-dark").bg);
  });

  it("un thème d'un seul fichier vaut pour les deux modes", () => {
    const custom = { "mon-theme": { bg: "#010203" } };
    expect(findScheme("mon-theme", "light", custom)).toEqual({
      scheme: custom["mon-theme"],
      mode: "dark",
    });
  });

  it("pose le style, les bordures et les étiquettes de méthode", () => {
    const root = document.createElement("div");
    const [settings, setSettings] = createSignal<ThemeSettings>({});
    createTheme(root, settings);
    expect({ ...root.dataset }).toMatchObject({ style: "flat", borders: "on", methods: "filled" });
    const size = (name: string) => root.style.getPropertyValue(`--uf-${name}`);
    expect([size("gap"), size("radius-md"), root.dataset.zones]).toEqual(["0px", "6px", "joined"]);
    setSettings({ radius: 90, gap: 5 });
    expect([size("gap"), size("radius-md"), size("radius-sm")]).toEqual(["5px", "16px", "11px"]);
    expect([size("zone-radius"), root.dataset.zones]).toEqual(["16px", "apart"]);
    setSettings({ style: "card", borders: false, methodStyle: "text" });
    expect([size("gap"), size("zone-radius")]).toEqual(["8px", ""]);
    expect({ ...root.dataset }).toMatchObject({ style: "card", borders: "off", methods: "text" });
  });
});
