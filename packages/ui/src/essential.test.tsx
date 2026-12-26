import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { file, health, openRequest, setup, stubLayout } from "./testApp";
import { axeViolations, entry, fakeRequests, fakeTrees } from "./testing";
import type { Transport } from "./transport";

stubLayout();

const open = async (transport: Partial<Transport> = {}) => {
  const context = setup({ essential: true, ...transport });
  await openRequest(context);
  return context;
};

describe("version web réduite (plan 83)", () => {
  it("ne montre que l'essentiel", async () => {
    // Commandes absentes du cœur de la page : les appeler est une erreur.
    const absent = vi.fn(async () => Promise.reject({ code: "command-unknown", args: {} }));
    const { user, container } = await open({
      gitOverview: absent,
      notesList: absent,
      assistantStatus: absent,
      requestVerifiesTls: absent,
    });
    const rail = within(screen.getAllByRole("navigation")[0]!);
    for (const name of [/^Variables/, /^History/])
      expect(rail.getByRole("button", { name })).toBeTruthy();
    for (const name of [/^Git/, /^Plugins/, /^Load test/, /^Run collection/])
      expect(screen.queryByRole("button", { name })).toBeNull();
    expect(screen.queryByRole("contentinfo", { name: /Git status/ })).toBeNull();
    const tabs = screen.getAllByRole("tab").map((tab) => tab.textContent);
    expect(tabs).not.toContain("Scripts");
    expect(tabs).not.toContain("Settings");
    await user.click(screen.getByRole("tab", { name: /^Auth/ }));
    const types = within(await screen.findByRole("combobox", { name: "Authentication type" }));
    expect(
      types.getAllByRole("option").map((option) => (option as HTMLOptionElement).value),
    ).toEqual(["none", "inherit", "apikey", "bearer", "basic", "oauth2"]);
    expect(absent).not.toHaveBeenCalled();
    expect(await axeViolations(container)).toEqual([]);
  });

  it("donne en un seul endroit la liste du bureau et le téléchargement", async () => {
    const { user } = await open();
    await user.click(screen.getByRole("button", { name: "More features in the desktop app" }));
    const dialog = within(await screen.findByRole("dialog"));
    for (const name of ["Automations", "Plugins", "Load tests"])
      expect(dialog.getByText(name)).toBeTruthy();
    expect(dialog.getByRole("link").getAttribute("href")).toBe(
      "https://u-fetch.herilanto.com/downloads/",
    );
  });

  it("règle l'apparence dans un petit panneau", async () => {
    const { user } = await open();
    await user.click(screen.getByRole("button", { name: /^Settings/ }));
    const dialog = within(await screen.findByRole("dialog", { name: "Settings" }));
    expect(await dialog.findByText("Accent color")).toBeTruthy();
    expect(dialog.queryByText("User-Agent")).toBeNull();
    expect(dialog.queryByRole("button", { name: /Edit/ })).toBeNull();
  });

  it("marque un élément avancé, sans l'ouvrir ni l'écrire", async () => {
    const requestSave = vi.fn<Transport["requestSave"]>();
    const socket = entry("ws", "Live orders");
    const files = { [health.path]: file("Health"), [socket.path]: file("Live orders") };
    const { user } = await open({
      ...fakeTrees({ C1: [health, socket] }).transport,
      ...fakeRequests(files).transport,
      requestSave,
    });
    const item = screen.getByRole("treeitem", { name: /Live orders/ });
    expect(within(item).getByText("desktop only")).toBeTruthy();
    await user.click(item);
    expect(await screen.findByText(/opens in the desktop app/)).toBeTruthy();
    expect(requestSave).not.toHaveBeenCalled();
  });

  it("annonce les scripts qui ne s'exécutent pas", async () => {
    await open({ requestDesktopOnly: async () => ({ scripts: true, auth: null }) });
    expect(await screen.findByText(/sent without running them/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Send" }).hasAttribute("disabled")).toBe(false);
  });

  it("bloque l'envoi sans l'authentification qu'il faut", async () => {
    const requestSend = vi.fn<Transport["requestSend"]>();
    const requestDesktopOnly = vi.fn(async () => ({ scripts: false, auth: "digest" }));
    const { user } = await open({ requestDesktopOnly, requestSend });
    expect((await screen.findByText(/“Digest” is only in the desktop app/)).role).toBe("alert");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Send" }).hasAttribute("disabled")).toBe(true),
    );
    await user.keyboard("{Control>}{Enter}{/Control}");
    expect(requestSend).not.toHaveBeenCalled();
    expect(requestDesktopOnly.mock.calls[0]).toEqual(["C1", health.path, expect.anything()]);
  });
});
