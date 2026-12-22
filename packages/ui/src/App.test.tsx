import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import type { JsonValue } from "./bindings";
import {
  axeViolations,
  collectionInfo,
  entry,
  fakeCollections,
  fakeRequests,
  fakeSettings,
  fakeTransport,
  fakeTrees,
  fakeVariables,
} from "./testing";
import type { Transport } from "./transport";
import { UI_STATE_KEY } from "./uiState";

// jsdom ne calcule aucune taille : l'arbre reçoit une hauteur pour que le
// virtualiseur affiche des lignes.
// Les poignées, elles, sont mises loin du pointeur : à (0, 0) comme tout le
// reste, elles capteraient chaque clic et aucun champ ne prendrait le focus.
const rect = Element.prototype.getBoundingClientRect;
const clientHeight = Object.getOwnPropertyDescriptor(Element.prototype, "clientHeight")!;
beforeAll(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  Element.prototype.getAnimations ??= () => [];
  Element.prototype.getBoundingClientRect = function () {
    return this.getAttribute("role") === "separator"
      ? new DOMRect(-1000, -1000, 8, 8)
      : rect.call(this);
  };
  Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
  Object.defineProperty(Element.prototype, "clientHeight", {
    configurable: true,
    get() {
      return (this as Element).getAttribute("role") === "tree" ? 600 : 0;
    },
  });
});
afterAll(() => {
  Element.prototype.getBoundingClientRect = rect;
  Object.defineProperty(Element.prototype, "clientHeight", clientHeight);
  vi.unstubAllGlobals();
});
afterEach(cleanup);

const users = entry("folder", "Users");
const getUser = entry("request", "Get user", users.path, { method: "POST" });
const health = entry("request", "Health");
const file = (name: string, extra: Record<string, JsonValue> = {}): JsonValue => ({
  format: 1,
  id: `id-${name.toLowerCase()}`,
  name,
  method: "GET",
  url: "https://example.test/health",
  ...extra,
});

function setup(overrides: Partial<Transport> = {}) {
  const collections = fakeCollections([collectionInfo("C1", "Shop")]);
  const trees = fakeTrees({ C1: [users, getUser, health] });
  const requests = fakeRequests({ [health.path]: file("Health") });
  const settings = fakeSettings();
  const transport = fakeTransport({
    ...collections.transport,
    ...trees.transport,
    ...requests.transport,
    ...settings.transport,
    ...overrides,
  });
  const view = render(<App transport={transport} />);
  return { ...view, collections, trees, requests, settings, user: userEvent.setup() };
}

async function openRequest(context: ReturnType<typeof setup>) {
  const nav = await screen.findAllByRole("button", { name: /Shop/ });
  await context.user.click(nav[0]!);
  const tree = await screen.findByRole("tree", { name: "Items of Shop" });
  await context.user.click(within(tree).getByRole("treeitem", { name: /Health/ }));
  return screen.findByRole("textbox", { name: "URL" });
}

describe("coque en cartes", () => {
  it("s'affiche sans violation d'accessibilité et signale ui_ready", async () => {
    const uiReady = vi.fn(async () => {});
    const { container } = setup({ uiReady });
    await screen.findByRole("heading", { name: "Collections", level: 1 });
    await waitFor(() => expect(uiReady).toHaveBeenCalledOnce());
    expect(await axeViolations(container)).toEqual([]);
  });

  it("replie la carte latérale et enregistre la disposition", async () => {
    const { user, collections } = setup();
    const separator = await screen.findByRole("separator", { name: "Resize sidebar" });
    await user.keyboard("{Control>}b{/Control}");
    expect(separator.isConnected).toBe(false);
    await waitFor(() =>
      expect(JSON.parse(collections.ui.get(UI_STATE_KEY)!)).toMatchObject({
        sidebar: { visible: false },
      }),
    );
  });

  it("ouvre la palette au clavier et lance une action", async () => {
    const { user } = setup();
    await screen.findByRole("heading", { name: "Collections", level: 1 });
    await user.keyboard("{Control>}k{/Control}");
    await user.type(await screen.findByRole("combobox"), "settings{Enter}");
    expect(await screen.findByRole("heading", { name: "Settings", level: 1 })).toBeTruthy();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("change de densité et de thème à chaud", async () => {
    const { user, settings } = setup();
    await user.click(await screen.findByRole("button", { name: "Switch density" }));
    await waitFor(() => expect(document.documentElement.dataset.density).toBe("compact"));
    const before = document.documentElement.dataset.mode;
    await user.click(screen.getByRole("button", { name: "Color mode" }));
    await waitFor(() => expect(document.documentElement.dataset.mode).not.toBe(before));
    expect(settings.user()).toMatchObject({ general: { density: "compact" } });
  });
});

describe("arbre", () => {
  it("se déplie, se filtre et supprime après confirmation", async () => {
    const context = setup();
    const { user, trees } = context;
    await openRequest(context);
    const tree = screen.getByRole("tree");
    expect(within(tree).queryByRole("treeitem", { name: /Get user/ })).toBeNull();
    await user.type(screen.getByRole("searchbox", { name: "Filter requests" }), "get");
    expect(within(tree).getByRole("treeitem", { name: /Get user/ })).toBeTruthy();
    expect(within(tree).queryByRole("treeitem", { name: /Health/ })).toBeNull();
    await user.clear(screen.getByRole("searchbox", { name: "Filter requests" }));
    tree.focus();
    await user.keyboard("{End}{Delete}");
    expect(trees.calls.some(([call]) => call === "delete")).toBe(false);
    await user.click(
      within(await screen.findByRole("dialog")).getByRole("button", { name: "Delete" }),
    );
    expect(trees.calls).toContainEqual(["delete", "C1", health.path]);
  });
});

describe("requête et réponse", () => {
  it("enregistre les modifications et synchronise l'URL et les paramètres", async () => {
    const context = setup();
    const { user, requests, container } = context;
    const url = await openRequest(context);
    await user.type(url, "?page=2");
    const table = screen.getByRole("table", { name: "Params" });
    expect(within(table).getByDisplayValue("page")).toBeTruthy();
    await user.type(within(table).getByDisplayValue("2"), "5");
    expect((url as HTMLInputElement).value).toBe("https://example.test/health?page=25");
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        url: "https://example.test/health?page=25",
      }),
    );
    expect(await axeViolations(container)).toEqual([]);
  });

  it("n'oublie pas la dernière frappe quand l'onglet se ferme", async () => {
    const context = setup();
    const url = await openRequest(context);
    await context.user.type(url, "z");
    await context.user.keyboard("{Control>}w{/Control}");
    await waitFor(() =>
      expect(context.requests.files.get(health.path)).toMatchObject({
        url: "https://example.test/healthz",
      }),
    );
  });

  it("réessaie après un échec d'enregistrement sans perdre le brouillon", async () => {
    const requestSave = vi
      .fn<Transport["requestSave"]>()
      .mockRejectedValueOnce({ code: "io", args: { path: "health", message: "busy" } })
      .mockResolvedValue(null);
    const context = setup({ requestSave });
    const url = await openRequest(context);
    await context.user.type(url, "z");
    await screen.findByRole("alert");
    await context.user.keyboard("{Control>}s{/Control}");
    await waitFor(() => expect(requestSave).toHaveBeenCalledTimes(2));
    expect(requestSave.mock.lastCall?.[2]).toMatchObject({ url: "https://example.test/healthz" });
  });

  it("envoie avec Ctrl+Entrée et affiche le statut", async () => {
    const context = setup();
    await context.user.click(await openRequest(context));
    await context.user.keyboard("{Control>}{Enter}{/Control}");
    const card = screen.getByRole("region", { name: "Response" });
    expect(await within(card).findByText("200 OK")).toBeTruthy();
  });

  it("demande confirmation avant d'envoyer vers un environnement protégé", async () => {
    const variables = fakeVariables({
      active: "E1",
      environments: [
        {
          id: "E1",
          name: "Prod",
          color: null,
          protected: true,
          active: true,
          path: "environments/prod.yaml",
          draft: {},
          variables: [],
        },
      ],
    });
    const context = setup(variables.transport);
    await openRequest(context);
    await screen.findByRole("option", { name: "Prod" });
    await context.user.click(screen.getByRole("button", { name: "Send" }));
    const dialog = await screen.findByRole("dialog");
    expect(context.requests.calls.some(([call]) => call === "send")).toBe(false);
    await context.user.click(within(dialog).getByRole("button", { name: "Send" }));
    expect(context.requests.calls).toContainEqual(["send", "C1"]);
  });
});
