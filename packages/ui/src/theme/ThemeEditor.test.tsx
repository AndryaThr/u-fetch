import { fireEvent, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Theme, ThemeInfo } from "../bindings";
import { setup, stubLayout } from "../testApp";
import { themeOf } from "../testing";
import type { Transport } from "../transport";

stubLayout();

/** Transport de thèmes en mémoire : liste, lecture, écriture et diffusion. */
function memoryThemes() {
  let list: ThemeInfo[] = [
    { id: "u-fetch-light", name: "u-fetch light", source: "builtin", dark: false, extends: null },
    { id: "u-fetch-dark", name: "u-fetch dark", source: "builtin", dark: true, extends: null },
  ];
  const docs: Record<string, Theme> = {
    "u-fetch-light": themeOf("u-fetch-light"),
    "u-fetch-dark": themeOf("u-fetch-dark"),
  };
  const listeners: ((themes: ThemeInfo[]) => void)[] = [];
  const save: [string, Theme][] = [];
  const changed = () => {
    for (const listener of listeners) listener(list);
  };
  const transport: Partial<Transport> = {
    themesList: async () => list,
    themeGet: async (name) => {
      const doc = docs[name];
      if (!doc) throw { code: "theme-not-found", args: { name } };
      return doc;
    },
    themeSave: async (name, theme) => {
      docs[name] = theme;
      save.push([name, theme]);
      const info: ThemeInfo = {
        id: name,
        name: theme.name ?? name,
        source: "user",
        dark: true,
        extends: null,
      };
      list = [...list.filter((item) => item.id !== name), info];
      changed();
      return info;
    },
    themeDelete: async (name) => {
      delete docs[name];
      list = list.filter((item) => item.id !== name);
      changed();
      return null;
    },
    themeExport: async (name) => `name: ${docs[name]?.name ?? name}\n`,
    themeImportVscode: async () => ({ ...themeOf("u-fetch-dark"), name: "One Dark Pro" }),
    onThemesChanged: async (listener) => {
      listeners.push(listener);
    },
  };
  return { transport, save };
}

async function openSettings(context: ReturnType<typeof setup>) {
  await context.user.keyboard("{Control>},{/Control}");
  await screen.findByRole("heading", { name: "Settings", level: 1 });
  await screen.findByLabelText("Hexadecimal value for accent");
}

describe("éditeur de schémas", () => {
  it("duplique un schéma intégré, aperçu en direct et l'enregistre", async () => {
    const api = memoryThemes();
    const context = setup(api.transport);
    await openSettings(context);
    expect(
      (screen.getByLabelText("Hexadecimal value for accent") as HTMLInputElement).disabled,
    ).toBe(true);
    await context.user.click(screen.getByRole("button", { name: "Duplicate" }));
    const accent = screen.getByLabelText("Hexadecimal value for accent");
    expect((accent as HTMLInputElement).disabled).toBe(false);
    await context.user.clear(accent);
    await context.user.type(accent, "#112233");
    const preview = screen.getByRole("group", { name: "Preview" });
    await waitFor(() =>
      expect(preview.style.getPropertyValue("--uf-color-accent")).toBe("#112233"),
    );
    await context.user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.save.length).toBe(1));
    expect(api.save[0]![0]).toBe("u-fetch-light-copie");
    expect(api.save[0]![1]?.colors?.accent).toBe("#112233");
    expect(
      await screen.findByRole("option", { name: /u-fetch-light \(copie\) \(custom\)/ }),
    ).toBeTruthy();
  });

  it("signale les paires de contraste insuffisantes en direct", async () => {
    const api = memoryThemes();
    const context = setup(api.transport);
    await openSettings(context);
    await context.user.click(screen.getByRole("button", { name: "Duplicate" }));
    const bg = screen.getByLabelText("Hexadecimal value for bg");
    await context.user.clear(bg);
    await context.user.type(bg, "#000000");
    const fg = screen.getByLabelText("Hexadecimal value for fg");
    await context.user.clear(fg);
    await context.user.type(fg, "#111111");
    expect(await screen.findByText(/fg on bg/)).toBeTruthy();
  });

  it("importe un thème VS Code et l'enregistre sous un identifiant dérivé", async () => {
    const api = memoryThemes();
    const context = setup(api.transport);
    await openSettings(context);
    await context.user.click(screen.getByText("Import a VS Code theme"));
    const area = screen.getByLabelText("Import a VS Code theme");
    fireEvent.change(area, { target: { value: '{"name":"One Dark Pro"}' } });
    await context.user.click(screen.getByRole("button", { name: "Import" }));
    await waitFor(() =>
      expect((screen.getByLabelText("Name") as HTMLInputElement).value).toBe("One Dark Pro"),
    );
    expect((screen.getByLabelText("Identifier") as HTMLInputElement).value).toBe("one-dark-pro");
    await context.user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(
        api.save.some(([id, theme]) => id === "one-dark-pro" && theme.name === "One Dark Pro"),
      ).toBe(true),
    );
  });
});
