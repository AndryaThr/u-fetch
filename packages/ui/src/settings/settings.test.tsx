import { cleanup, fireEvent, render, screen, waitFor } from "@solidjs/testing-library";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import schema from "../../../../schemas/settings.schema.json?raw";
import { AppContext } from "../context";
import { createI18n, LANGUAGES } from "../i18n";
import { createFonts } from "../theme/fonts";
import { fakeSettings, fakeTransport } from "../testing";
import { createSettings, fields, labelId } from "./settings";
import { SettingsView } from "./SettingsView";
import { createCollections } from "../collections/store";
import { createTrees } from "../tree/store";

beforeEach(() => localStorage.clear());
afterEach(cleanup);

describe("champs générés depuis le schéma", () => {
  it("couvrent chaque type de widget", () => {
    const all = fields(schema);
    const kind = (path: string) => all.find((f) => f.path === path)?.kind;
    expect(kind("general.language")).toBe("enum");
    expect(kind("general.confirmations.deleteItem")).toBe("boolean");
    expect(kind("requestDefaults.timeoutMs")).toBe("integer");
    expect(kind("fonts.ui.lineHeight")).toBe("number");
    expect(kind("requestDefaults.userAgent")).toBe("string");
    expect(kind("requestDefaults.defaultHeaders")).toBe("list");
    expect(all.find((f) => f.path === "general.theme")?.options).toEqual([
      "system",
      "light",
      "dark",
    ]);
  });

  it("ont un libellé et une aide dans chaque langue", () => {
    for (const language of LANGUAGES) {
      const { t } = createI18n(language);
      for (const { path, category } of fields(schema)) {
        const id = labelId(path);
        expect(t(id), `${language} ${id}`).not.toBe(id);
        expect(t(`${id}-help`), `${language} ${id}-help`).not.toBe(`${id}-help`);
        expect(t(`settings-category-${category}`)).not.toBe(`settings-category-${category}`);
      }
    }
  });
});

function renderView() {
  const fake = fakeSettings();
  const transport = fakeTransport(fake.transport);
  const i18n = createI18n("en");
  const settings = createSettings(transport);
  const fonts = createFonts(
    document.createElement("div"),
    () => undefined,
    () => [],
    {
      write: () => {},
      reset: () => {},
    },
  );
  render(() => (
    <AppContext.Provider
      value={{
        i18n,
        transport,
        settings,
        fonts,
        systemFonts: () => ["Arial"],
        collections: createCollections(transport),
        trees: createTrees(transport),
      }}
    >
      <SettingsView />
    </AppContext.Provider>
  ));
  return fake;
}

describe("écran des paramètres", () => {
  it("affiche un widget par type et la provenance", async () => {
    renderView();
    const timeout = (await screen.findByLabelText("Timeout (ms)")) as HTMLInputElement;
    expect(timeout.type).toBe("number");
    expect(timeout.value).toBe("30000");
    expect((screen.getByLabelText("Follow redirects") as HTMLInputElement).checked).toBe(true);
    expect(screen.getByLabelText("HTTP version").tagName).toBe("SELECT");
    expect(screen.getByLabelText("Default headers").tagName).toBe("TEXTAREA");
    expect(screen.getAllByText("Value from: default").length).toBeGreaterThan(10);
  });

  it("écrit dans la couche utilisateur et revient à la valeur héritée", async () => {
    const fake = renderView();
    const timeout = await screen.findByLabelText("Timeout (ms)");
    fireEvent.change(timeout, { target: { value: "5000" } });
    await screen.findByText("Value from: user");
    expect(fake.user()).toEqual({ requestDefaults: { timeoutMs: 5000 } });
    fireEvent.click(screen.getByRole("button", { name: "Back to inherited value" }));
    await waitFor(() => expect(screen.queryByText("Value from: user")).toBeNull());
    expect((timeout as HTMLInputElement).value).toBe("30000");
  });

  it("suit une modification externe du fichier", async () => {
    const fake = renderView();
    await screen.findByLabelText("Timeout (ms)");
    fake.replace({ requestDefaults: { timeoutMs: 42 } });
    await waitFor(() =>
      expect((screen.getByLabelText("Timeout (ms)") as HTMLInputElement).value).toBe("42"),
    );
  });

  it("filtre par recherche", async () => {
    renderView();
    await screen.findByLabelText("Timeout (ms)");
    fireEvent.input(screen.getByRole("searchbox"), { target: { value: "redirect" } });
    expect(screen.queryByLabelText("Timeout (ms)")).toBeNull();
    expect(screen.getByLabelText("Follow redirects")).toBeTruthy();
  });
});
