import { cleanup, configure, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterAll, afterEach, beforeAll, vi } from "vitest";
import { App } from "./App";
import type { JsonValue } from "./bindings";
import {
  collectionInfo,
  entry,
  fakeCollections,
  fakeRequests,
  fakeSettings,
  fakeTransport,
  fakeTrees,
} from "./testing";
import type { Transport } from "./transport";

// Un module chargé à la demande dépasse la seconde par défaut sur une machine occupée.
configure({ asyncUtilTimeout: 5_000 });

// jsdom ne calcule aucune taille : l'arbre reçoit une hauteur pour que le
// virtualiseur affiche des lignes.
// Les poignées, elles, sont mises loin du pointeur : à (0, 0) comme tout le
// reste, elles capteraient chaque clic et aucun champ ne prendrait le focus.
const rect = Element.prototype.getBoundingClientRect;
const clientHeight = Object.getOwnPropertyDescriptor(Element.prototype, "clientHeight")!;
/** À appeler une fois par fichier de test : mesures simulées et nettoyage. */
export function stubLayout() {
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
    Range.prototype.getBoundingClientRect ??= () => new DOMRect();
    Object.defineProperty(Element.prototype, "clientHeight", {
      configurable: true,
      get() {
        return ["tree", "listbox", "list"].includes((this as Element).getAttribute("role") ?? "")
          ? 600
          : 0;
      },
    });
  });
  afterAll(() => {
    Element.prototype.getBoundingClientRect = rect;
    Object.defineProperty(Element.prototype, "clientHeight", clientHeight);
    vi.unstubAllGlobals();
  });
  afterEach(cleanup);
}

export const users = entry("folder", "Users");
export const getUser = entry("request", "Get user", users.path, { method: "POST" });
export const health = entry("request", "Health");
export const file = (name: string, extra: Record<string, JsonValue> = {}): JsonValue => ({
  format: 1,
  id: `id-${name.toLowerCase()}`,
  name,
  method: "GET",
  url: "https://example.test/health",
  ...extra,
});

export function setup(overrides: Partial<Transport> = {}) {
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

export async function openRequest(context: ReturnType<typeof setup>) {
  const nav = await screen.findAllByRole("button", { name: /Shop/ });
  await context.user.click(nav[0]!);
  const tree = await screen.findByRole("tree", { name: "Items of Shop" });
  await context.user.click(within(tree).getByRole("treeitem", { name: /Health/ }));
  return screen.findByRole("textbox", { name: "URL" });
}
