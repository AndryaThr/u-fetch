import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { createFonts, MAX_SIZE, zoneOf } from "./fonts";

function setup(system: string[] = []) {
  const root = document.createElement("div");
  const [systemFonts, setSystemFonts] = createSignal<readonly string[]>(system);
  const fonts = createRoot(() => createFonts(root, systemFonts));
  const css = (name: string) => root.style.getPropertyValue(name);
  return { fonts, css, setSystemFonts };
}

describe("polices par zone", () => {
  it("écrit les variables CSS de chaque zone", () => {
    const { css } = setup();
    expect(css("--uf-font-ui-family")).toBe('"Inter", system-ui, sans-serif');
    expect(css("--uf-font-editor-family")).toBe('"JetBrains Mono", ui-monospace, monospace');
    expect(css("--uf-font-console-size")).toBe("12px");
    expect(css("--uf-font-output-ligatures")).toBe("none");
  });

  it("change une zone sans toucher aux autres", () => {
    const { fonts, css } = setup();
    fonts.set("output", { family: "Geist Mono", line: 1.8, weight: 600, ligatures: true });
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
    fonts.set("editor", { line: 9 });
    expect(fonts.get("editor").line).toBe(2.5);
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
