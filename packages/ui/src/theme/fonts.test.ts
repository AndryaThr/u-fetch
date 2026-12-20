import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { createFonts, MAX_SIZE, zoneOf, type FontSettings } from "./fonts";

function setup(system: string[] = []) {
  const root = document.createElement("div");
  const [systemFonts, setSystemFonts] = createSignal<readonly string[]>(system);
  const [settings, setSettings] = createSignal<FontSettings>({});
  const writes: [string, unknown][] = [];
  const fonts = createRoot(() =>
    createFonts(root, settings, systemFonts, {
      write: (path, value) => {
        writes.push([path, value]);
        const [, zone, key] = path.split(".") as [string, keyof FontSettings, string];
        setSettings((s) => ({ ...s, [zone]: { ...s[zone], [key]: value } }));
      },
      reset: (path) => {
        const zone = path.split(".")[1] as keyof FontSettings;
        setSettings((s) => ({ ...s, [zone]: undefined }));
      },
    }),
  );
  const css = (name: string) => root.style.getPropertyValue(name);
  return { fonts, css, setSystemFonts, writes };
}

describe("polices par zone", () => {
  it("écrit les variables CSS de chaque zone", () => {
    const { css } = setup();
    expect(css("--uf-font-ui-family")).toBe('"Inter", system-ui, sans-serif');
    expect(css("--uf-font-editor-family")).toBe('"JetBrains Mono", ui-monospace, monospace');
    expect(css("--uf-font-console-size")).toBe("12px");
    expect(css("--uf-font-output-ligatures")).toBe("none");
  });

  it("change une zone sans toucher aux autres, via les paramètres", () => {
    const { fonts, css, writes } = setup();
    fonts.set("output", { family: "Geist Mono", lineHeight: 1.8, weight: 600, ligatures: true });
    expect(writes.map(([p]) => p)).toEqual([
      "fonts.output.family",
      "fonts.output.lineHeight",
      "fonts.output.weight",
      "fonts.output.ligatures",
    ]);
    expect(css("--uf-font-output-family")).toBe(
      '"Geist Mono", "IBM Plex Mono", ui-monospace, monospace',
    );
    expect(css("--uf-font-output-line")).toBe("1.8");
    expect(css("--uf-font-output-weight")).toBe("600");
    expect(css("--uf-font-output-ligatures")).toBe("normal");
    expect(css("--uf-font-editor-family")).toBe('"JetBrains Mono", ui-monospace, monospace');
  });

  it("retombe sur le défaut si la police n'est ni embarquée ni installée", () => {
    const { fonts, css, setSystemFonts } = setup();
    fonts.set("ui", { family: "Segoe UI" });
    expect(fonts.missing("ui")).toBe(true);
    expect(css("--uf-font-ui-family")).toBe('"Inter", system-ui, sans-serif');
    setSystemFonts(["Segoe UI"]);
    expect(fonts.missing("ui")).toBe(false);
    expect(css("--uf-font-ui-family")).toBe('"Segoe UI", "Inter", system-ui, sans-serif');
  });

  it("zoome dans les bornes et réinitialise", () => {
    const { fonts, css } = setup();
    fonts.zoom("editor", 1);
    expect(css("--uf-font-editor-size")).toBe("14px");
    for (let i = 0; i < 40; i++) fonts.zoom("editor", 1);
    expect(fonts.get("editor").size).toBe(MAX_SIZE);
    fonts.set("editor", { lineHeight: 9 });
    expect(fonts.get("editor").lineHeight).toBe(2.5);
    fonts.reset("editor");
    expect(fonts.get("editor").size).toBe(13);
  });

  it("trouve la zone d'un élément", () => {
    const outer = document.createElement("div");
    outer.dataset.zone = "console";
    const inner = document.createElement("span");
    outer.append(inner);
    expect(zoneOf(inner)).toBe("console");
    expect(zoneOf(document.createElement("p"))).toBe("ui");
    expect(zoneOf(null)).toBe("ui");
  });
});
