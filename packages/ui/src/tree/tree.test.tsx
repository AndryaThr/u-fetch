import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { afterAll, afterEach, beforeAll, describe, expect, it } from "vitest";
import { App } from "../App";
import {
  axeViolations,
  collectionInfo,
  entry,
  fakeCollections,
  fakeTransport,
  fakeTrees,
} from "../testing";
import { visibleRows } from "./store";

afterEach(cleanup);

// jsdom ne calcule aucune taille : le conteneur de l'arbre reçoit une hauteur
// pour que le virtualiseur affiche des lignes.
const clientHeight = Object.getOwnPropertyDescriptor(Element.prototype, "clientHeight")!;
beforeAll(() => {
  Object.defineProperty(Element.prototype, "clientHeight", {
    configurable: true,
    get() {
      return (this as Element).classList.contains("uf-tree-scroll") ? 600 : 0;
    },
  });
});
afterAll(() => Object.defineProperty(Element.prototype, "clientHeight", clientHeight));

const users = entry("folder", "Users");
const getUser = entry("request", "Get user", users.path, { method: "POST" });
const health = entry("request", "Health");

async function setup() {
  const collections = fakeCollections([collectionInfo("C1", "Shop")]);
  const trees = fakeTrees({ C1: [users, getUser, health] }, [
    {
      collectionId: "C1",
      path: getUser.path,
      itemId: getUser.id,
      line: 5,
      column: 6,
      preview: "url: https://api.example/users",
    },
  ]);
  const { container } = render(() => (
    <App transport={fakeTransport({ ...collections.transport, ...trees.transport })} />
  ));
  fireEvent.click(await screen.findByRole("button", { name: "Shop" }));
  const tree = await screen.findByRole("tree", { name: "Items of Shop" });
  return { trees, tree, container };
}

const items = () =>
  screen.getAllByRole("treeitem").map((i) => i.querySelector(".uf-tree-name")?.textContent);
const key = (target: Element, k: string, extra: KeyboardEventInit = {}) =>
  fireEvent.keyDown(target, { key: k, ...extra });

describe("lignes visibles", () => {
  it("masque les enfants des dossiers repliés et donne niveaux et positions", () => {
    expect(visibleRows([users, getUser, health], new Set()).map((r) => r.entry.name)).toEqual([
      "Users",
      "Health",
    ]);
    const rows = visibleRows([users, getUser, health], new Set([users.path]));
    expect(rows.map((r) => [r.entry.name, r.depth, r.position, r.siblings, r.hasChildren])).toEqual(
      [
        ["Users", 0, 1, 2, true],
        ["Get user", 1, 1, 1, false],
        ["Health", 0, 2, 2, false],
      ],
    );
  });
});

describe("Arbre de la collection", () => {
  it("s'affiche dans la barre latérale, sans violation d'accessibilité", async () => {
    const { container } = await setup();
    expect(items()).toEqual(["Users", "Health"]);
    expect(await axeViolations(container)).toEqual([]);
  });

  it("se parcourt au clavier et déplie les dossiers", async () => {
    const { tree } = await setup();
    tree.focus();
    fireEvent.focus(tree);
    const selected = () => screen.getAllByRole("treeitem").find((i) => i.ariaSelected === "true");
    expect(selected()?.textContent).toContain("Users");
    key(tree, "ArrowRight");
    await waitFor(() => expect(items()).toEqual(["Users", "Get user", "Health"]));
    expect(screen.getAllByRole("treeitem")[0]!.getAttribute("aria-expanded")).toBe("true");
    key(tree, "ArrowDown");
    expect(selected()?.textContent).toContain("Get user");
    expect(selected()?.getAttribute("aria-level")).toBe("2");
    expect(tree.getAttribute("aria-activedescendant")).toBe(selected()?.id);
    key(tree, "ArrowLeft");
    expect(selected()?.textContent).toContain("Users");
    key(tree, "ArrowLeft");
    await waitFor(() => expect(items()).toEqual(["Users", "Health"]));
  });

  it("crée une requête puis la renomme sur place", async () => {
    const { trees } = await setup();
    fireEvent.click(screen.getByRole("button", { name: "New request" }));
    const input = await screen.findByLabelText("Rename");
    expect(document.activeElement).toBe(input);
    fireEvent.input(input, { target: { value: "List orders" } });
    key(input, "Enter");
    await waitFor(() => expect(items()).toContain("List orders"));
    expect(trees.calls).toContainEqual(["create", "C1", "request", null, "New request"]);
    expect(trees.calls.at(-1)).toEqual([
      "rename",
      "C1",
      "collection/new-request.req.yaml",
      "List orders",
    ]);
  });

  it("renomme avec F2, supprime avec Suppr après confirmation", async () => {
    const { tree, trees } = await setup();
    tree.focus();
    fireEvent.focus(tree);
    key(tree, "ArrowDown");
    key(tree, "F2");
    const input = await screen.findByLabelText("Rename");
    key(input, "Escape");
    expect(screen.queryByLabelText("Rename")).toBeNull();
    key(tree, "Delete");
    const dialog = await screen.findByRole("dialog", { name: /Delete “Health”/ });
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(items()).toEqual(["Users"]));
    expect(trees.calls).toContainEqual(["delete", "C1", health.path]);
  });

  it("déplace au clavier (Alt+flèches) et par glisser-déposer", async () => {
    const { tree, trees } = await setup();
    tree.focus();
    fireEvent.focus(tree);
    key(tree, "ArrowDown", { altKey: true });
    await waitFor(() => expect(items()).toEqual(["Health", "Users"]));
    expect(trees.calls).toContainEqual(["move", "C1", users.path, null, 1]);

    const [healthRow, usersRow] = screen.getAllByRole("treeitem");
    fireEvent.dragStart(healthRow!);
    fireEvent.drop(usersRow!);
    // Déposé sur un dossier : à la fin de ce dossier, déplié.
    await waitFor(() => expect(items()).toEqual(["Users", "Get user", "Health"]));
    expect(trees.calls.at(-1)).toEqual(["move", "C1", health.path, users.path, 2 ** 32 - 1]);
  });

  it("ouvre le menu contextuel au clavier et duplique", async () => {
    const { tree, trees } = await setup();
    tree.focus();
    fireEvent.focus(tree);
    key(tree, "ArrowDown");
    key(tree, "F10", { shiftKey: true });
    const menu = await screen.findByRole("menu", { name: "Health" });
    const first = within(menu).getAllByRole("menuitem")[0]!;
    expect(document.activeElement).toBe(first);
    // Nouvelle requête GraphQL, Nouveau dossier, Renommer, puis Dupliquer.
    key(menu, "ArrowDown");
    key(menu, "ArrowDown");
    key(menu, "ArrowDown");
    key(menu, "ArrowDown");
    expect(document.activeElement?.textContent).toContain("Duplicate");
    fireEvent.click(document.activeElement!);
    await waitFor(() => expect(items()).toContain("Health copy"));
    expect(trees.calls).toContainEqual(["duplicate", "C1", health.path, "Health copy"]);
    expect(screen.queryByRole("menu")).toBeNull();
  });
});

describe("Recherche", () => {
  it("cherche dans les noms et le contenu de la collection", async () => {
    const { trees, container } = await setup();
    fireEvent.keyDown(window, { key: "F", ctrlKey: true, shiftKey: true });
    const input = await screen.findByLabelText("Search names and content");
    expect((screen.getByLabelText("In") as HTMLSelectElement).value).toBe("C1");
    fireEvent.input(input, { target: { value: "user" } });
    const names = await screen.findByRole("list", { name: "Names" }, { timeout: 2000 });
    const found = within(names)
      .getAllByRole("button")
      .map((b) => b.textContent);
    expect(found).toContain("Get user");
    const content = await screen.findByRole("list", { name: "Content" });
    expect(
      within(content).getByText(/Shop · collection\/users\/get-user\.req\.yaml:5:6/),
    ).toBeTruthy();
    expect(within(content).getByText("user", { selector: "mark" })).toBeTruthy();
    expect(await screen.findByText("One match.")).toBeTruthy();
    expect(trees.calls).toContainEqual(["search", "user", "C1"]);
    expect(await axeViolations(container)).toEqual([]);
  });
});
