import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Theme, ThemeInfo } from "../bindings";
import { setup, stubLayout } from "../testApp";
import { themeOf } from "../testing";
import { createI18n, LANGUAGES } from "../i18n";
import type { Transport } from "../transport";
import { resolveScheme } from "./apply";
import { tokenName } from "./ThemeEditor";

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

async function openEditor(context: ReturnType<typeof setup>) {
  await context.user.keyboard("{Control>},{/Control}");
  await context.user.click(await screen.findByRole("button", { name: "Edit the schemes" }));
  await screen.findByLabelText("Hexadecimal value for Accent");
  return within(screen.getByRole("dialog", { name: "Color scheme editor" }));
}

describe("éditeur de schémas", () => {
  it("nomme chaque couleur dans les trois langues", () => {
    const scheme = Object.keys(resolveScheme("u-fetch-light"));
    for (const language of LANGUAGES) {
      const { t } = createI18n(language);
      const unnamed = scheme.filter((token) => tokenName(t, token) === token);
      expect(unnamed, language).toEqual([]);
    }
  });

  it("duplique un schéma intégré, aperçu en direct, et enregistre ses deux modes", async () => {
    const api = memoryThemes();
    const { user, ...context } = setup(api.transport);
    const editor = await openEditor({ user, ...context });
    const accent = () => editor.getByLabelText<HTMLInputElement>("Hexadecimal value for Accent");
    expect(accent().disabled).toBe(true);
    await user.click(editor.getByRole("button", { name: "Duplicate" }));
    expect(accent().disabled).toBe(false);
    await user.clear(accent());
    await user.type(accent(), "#112233");
    const preview = editor.getByRole("group", { name: "Preview" });
    await waitFor(() =>
      expect(preview.style.getPropertyValue("--uf-color-accent")).toBe("#112233"),
    );
    // L'autre mode garde ses couleurs, et l'aperçu les montre.
    await user.click(editor.getByRole("radio", { name: "Dark" }));
    const dark = themeOf("u-fetch-dark").colors!.accent;
    await waitFor(() => expect(preview.style.getPropertyValue("--uf-color-accent")).toBe(dark));
    await user.click(editor.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.save.length).toBe(2));
    expect(api.save.map(([id, theme]) => [id, theme.name, theme.colors?.accent])).toEqual([
      ["u-fetch-copy-light", "u-fetch (copy) light", "#112233"],
      ["u-fetch-copy-dark", "u-fetch (copy) dark", dark],
    ]);
    expect(await editor.findByRole("option", { name: "u-fetch (copy) (custom)" })).toBeTruthy();
    expect(editor.getByLabelText<HTMLInputElement>("Identifier").disabled).toBe(true);
  });

  it("choisit une couleur dans la palette", async () => {
    const { user, ...context } = setup(memoryThemes().transport);
    const editor = await openEditor({ user, ...context });
    await user.click(editor.getByRole("button", { name: "Duplicate" }));
    await user.click(editor.getByRole("button", { name: "Color picker for Accent" }));
    const danger = themeOf("u-fetch-light").colors!.danger!.toLowerCase();
    await user.click(await screen.findByRole("button", { name: danger }));
    await waitFor(() =>
      expect(editor.getByLabelText<HTMLInputElement>("Hexadecimal value for Accent").value).toBe(
        danger,
      ),
    );
  });

  it("signale les paires de contraste insuffisantes en direct", async () => {
    const { user, ...context } = setup(memoryThemes().transport);
    const editor = await openEditor({ user, ...context });
    await user.click(editor.getByRole("button", { name: "Duplicate" }));
    for (const [token, color] of [
      ["Background", "#000000"],
      ["Text", "#111111"],
    ] as const)
      fireEvent.change(editor.getByLabelText(`Hexadecimal value for ${token}`), {
        target: { value: color },
      });
    expect(await editor.findByText(/^Text on Background:/)).toBeTruthy();
  });

  it("importe un thème VS Code : un seul mode, l'autre se crée", async () => {
    const api = memoryThemes();
    const { user, ...context } = setup(api.transport);
    const editor = await openEditor({ user, ...context });
    await user.click(editor.getByRole("button", { name: "Import a VS Code theme" }));
    fireEvent.change(editor.getByRole("textbox", { name: "Import a VS Code theme" }), {
      target: { value: '{"name":"One Dark Pro"}' },
    });
    await user.click(editor.getByRole("button", { name: "Import" }));
    await waitFor(() =>
      expect(editor.getByLabelText<HTMLInputElement>("Name").value).toBe("One Dark Pro"),
    );
    expect(editor.getByLabelText<HTMLInputElement>("Identifier").value).toBe("one-dark-pro");
    expect(editor.getByRole<HTMLInputElement>("radio", { name: "Dark" }).checked).toBe(true);
    await user.click(editor.getByRole("radio", { name: "Light" }));
    await user.click(editor.getByRole("button", { name: "Create this version" }));
    await editor.findByLabelText("Hexadecimal value for Accent");
    await user.click(editor.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(api.save.map(([id]) => id).sort()).toEqual([
        "one-dark-pro-dark",
        "one-dark-pro-light",
      ]),
    );
  });

  it("ne perd pas des modifications sans accord", async () => {
    const { user, ...context } = setup(memoryThemes().transport);
    const editor = await openEditor({ user, ...context });
    await user.click(editor.getByRole("button", { name: "Duplicate" }));
    await user.click(editor.getByRole("button", { name: "Close" }));
    await user.click(editor.getByRole("button", { name: "Keep editing" }));
    expect(screen.queryByRole("dialog", { name: "Color scheme editor" })).toBeTruthy();
    await user.click(editor.getByRole("button", { name: "Close" }));
    await user.click(editor.getByRole("button", { name: "Discard" }));
    expect(screen.queryByRole("dialog", { name: "Color scheme editor" })).toBeNull();
  });
});
