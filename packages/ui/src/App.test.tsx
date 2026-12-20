import { cleanup, fireEvent, render, screen, waitFor } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "./App";
import { axeViolations, fakeTransport } from "./testing";

const transport = (systemLanguage: string) =>
  fakeTransport({
    appInfo: async () => ({ name: "u-fetch", version: "1.2.3", systemLanguage }),
  });

const ctrl = (key: string, extra: KeyboardEventInit = {}) =>
  fireEvent.keyDown(window, { key, ctrlKey: true, ...extra });

afterEach(cleanup);

async function openPaletteAndRun(label: string) {
  await screen.findAllByRole("tab"); // état de la coque lu
  ctrl("k");
  const input = await screen.findByRole("combobox");
  fireEvent.input(input, { target: { value: label } });
  await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
  fireEvent.keyDown(input, { key: "Enter" });
}

describe("App", () => {
  it("affiche les informations reçues par le transport, dans la langue du système", async () => {
    render(() => <App transport={transport("fr")} />);
    expect(await screen.findByText("Version 1.2.3")).toBeTruthy();
    expect(screen.getByRole("tab", { name: /Accueil/ })).toBeTruthy();
  });

  it("change de langue à chaud depuis les paramètres", async () => {
    render(() => <App transport={transport("en")} />);
    await screen.findByText("Version 1.2.3");
    await openPaletteAndRun("Settings");
    const select = await screen.findByLabelText("Language");
    fireEvent.change(select, { target: { value: "es" } });
    expect(await screen.findByLabelText("Idioma")).toBeTruthy();
    expect(screen.getByRole("tab", { name: /Ajustes/ })).toBeTruthy();
  });

  it("règle la police d'une zone avec effet immédiat, sans toucher aux autres", async () => {
    render(() => <App transport={transport("en")} />);
    await openPaletteAndRun("Settings");
    const root = document.documentElement.style;
    fireEvent.change(await screen.findByLabelText("Editors: font"), {
      target: { value: "Fira Code" },
    });
    await waitFor(() =>
      expect(root.getPropertyValue("--uf-font-editor-family")).toContain('"Fira Code"'),
    );
    expect(root.getPropertyValue("--uf-font-output-family")).toContain('"IBM Plex Mono"');
  });
});

describe("Palette", () => {
  it("s'ouvre au clavier, filtre, exécute et rend le focus", async () => {
    render(() => <App transport={transport("en")} />);
    const startTab = await screen.findByRole("tab", { name: /Start/ });
    startTab.focus();
    ctrl("k");
    const input = await screen.findByRole("combobox");
    expect(document.activeElement).toBe(input);
    expect(screen.getByRole("dialog")).toBeTruthy();

    // Le focus reste piégé dans la palette.
    fireEvent.keyDown(input, { key: "Tab" });
    expect(document.activeElement).toBe(input);

    fireEvent.input(input, { target: { value: "new tab" } });
    await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
    expect(input.getAttribute("aria-activedescendant")).toBe(screen.getByRole("option").id);
    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getAllByRole("tab")).toHaveLength(2);

    ctrl("k");
    fireEvent.keyDown(await screen.findByRole("combobox"), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("se parcourt aux flèches", async () => {
    render(() => <App transport={transport("en")} />);
    await screen.findAllByRole("tab");
    ctrl("k");
    const input = await screen.findByRole("combobox");
    await waitFor(() => expect(screen.getAllByRole("option").length).toBeGreaterThan(2));
    const selected = () =>
      screen.getAllByRole("option").findIndex((o) => o.ariaSelected === "true");
    expect(selected()).toBe(0);
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(selected()).toBe(1);
    fireEvent.keyDown(input, { key: "ArrowUp" });
    fireEvent.keyDown(input, { key: "ArrowUp" });
    expect(selected()).toBe(screen.getAllByRole("option").length - 1);
  });
});

describe("Onglets au clavier", () => {
  it("ouvre, ferme, rouvre et navigue aux flèches", async () => {
    render(() => <App transport={transport("en")} />);
    await screen.findByRole("tab", { name: /Start/ });
    ctrl("t");
    ctrl("t");
    expect(screen.getAllByRole("tab")).toHaveLength(3);
    const tabs = screen.getAllByRole("tab");
    expect(tabs[2]!.ariaSelected).toBe("true");

    tabs[2]!.focus();
    fireEvent.keyDown(tabs[2]!, { key: "ArrowLeft" });
    expect(screen.getAllByRole("tab")[1]!.ariaSelected).toBe("true");
    expect(document.activeElement).toBe(screen.getAllByRole("tab")[1]);

    fireEvent.keyDown(document.activeElement!, { key: "Delete" });
    expect(screen.getAllByRole("tab")).toHaveLength(2);
    ctrl("T", { shiftKey: true });
    expect(screen.getAllByRole("tab")).toHaveLength(3);
    ctrl("w");
    ctrl("w");
    ctrl("w");
    expect(screen.queryAllByRole("tab")).toHaveLength(0);
    expect(screen.getByText(/No open tab/)).toBeTruthy();
  });

  it("garde les onglets d'une session à l'autre, dans la base globale", async () => {
    const shared = transport("en");
    const first = render(() => <App transport={shared} />);
    await screen.findByRole("tab");
    ctrl("t");
    first.unmount();
    render(() => <App transport={shared} />);
    expect(await screen.findAllByRole("tab")).toHaveLength(2);
  });
});

describe("Accessibilité", () => {
  it("coque, palette et paramètres sans violation axe-core", async () => {
    const { container } = render(() => <App transport={transport("en")} />);
    await screen.findByText("Version 1.2.3");
    expect(await axeViolations(container)).toEqual([]);
    await openPaletteAndRun("Settings");
    await screen.findByLabelText("Language");
    expect(await axeViolations(container)).toEqual([]);
    ctrl("k");
    await screen.findByRole("dialog");
    expect(await axeViolations(container)).toEqual([]);
  });
});
