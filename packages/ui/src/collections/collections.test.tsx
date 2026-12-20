import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../App";
import type { CollectionInfo } from "../bindings";
import { axeViolations, collectionInfo, fakeCollections, fakeTransport } from "../testing";

afterEach(cleanup);

function setup(initial: CollectionInfo[] = []) {
  const fake = fakeCollections(initial);
  const { container } = render(() => <App transport={fakeTransport(fake.transport)} />);
  return Object.assign(fake, { container });
}

const list = () => screen.getByRole("list", { name: "All collections" });

describe("Gestionnaire de collections", () => {
  it("affiche l'état vide et la liste, sans violation d'accessibilité", async () => {
    const { container } = setup();
    expect(await screen.findByText(/No collections yet/)).toBeTruthy();
    expect(await axeViolations(container)).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Clone" }));
    expect(await axeViolations(container)).toEqual([]);
  });

  it("liste et favoris sans violation d'accessibilité", async () => {
    const { container } = setup([
      collectionInfo("A", "Alpha", { favorite: true, tags: ["web"], color: "#336699" }),
      collectionInfo("B", "Beta", { missing: true }),
    ]);
    await screen.findByRole("list", { name: "Favorites" });
    expect(await axeViolations(container)).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Edit Alpha" }));
    expect(await axeViolations(container)).toEqual([]);
  });

  it("crée une collection puis l'ouvre dans un onglet", async () => {
    const fake = setup();
    fireEvent.click(await screen.findByRole("button", { name: "New collection" }));
    const dialog = screen.getByRole("dialog", { name: "New collection" });
    const name = within(dialog).getByLabelText("Name");
    expect(document.activeElement).toBe(name);
    fireEvent.input(name, { target: { value: "Shop" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Browse…" }));
    await waitFor(() =>
      expect((within(dialog).getByLabelText("Parent folder") as HTMLInputElement).value).toBe(
        "/picked/folder",
      ),
    );
    fireEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    expect(await screen.findByRole("tab", { name: /Shop/ })).toBeTruthy();
    expect(fake.calls).toContainEqual(["create", "/picked/folder", "Shop"]);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(await fake.transport.recentsList()).toHaveLength(1);
  });

  it("clone un dépôt en affichant la progression", async () => {
    const fake = setup();
    fireEvent.click(await screen.findByRole("button", { name: "Clone" }));
    const dialog = screen.getByRole("dialog", { name: "Clone a repository" });
    fireEvent.input(within(dialog).getByLabelText(/Repository URL/), {
      target: { value: "git@host:team/repo.git" },
    });
    fireEvent.submit(
      within(dialog)
        .getByLabelText(/Repository URL/)
        .closest("form")!,
    );
    expect(await screen.findByRole("tab", { name: /repo/ })).toBeTruthy();
    expect(fake.calls).toContainEqual(["clone", "git@host:team/repo.git", null]);
  });

  it("filtre par recherche floue et masque les archivées", async () => {
    setup([
      collectionInfo("A", "Shop API", { tags: ["web"] }),
      collectionInfo("B", "Billing"),
      collectionInfo("C", "Old", { archived: true }),
    ]);
    await screen.findByRole("button", { name: "Billing" });
    expect(within(list()).queryByText("Old")).toBeNull();
    fireEvent.click(screen.getByLabelText("Show archived"));
    expect(await within(list()).findByText("Old")).toBeTruthy();
    fireEvent.input(screen.getByLabelText("Search collections"), { target: { value: "web" } });
    await waitFor(() => expect(within(list()).getAllByRole("listitem")).toHaveLength(1));
    expect(within(list()).getByText("Shop API")).toBeTruthy();
  });

  it("gère les favoris : bascule, tri au clavier, raccourci Ctrl+n", async () => {
    const fake = setup([collectionInfo("A", "Alpha"), collectionInfo("B", "Beta")]);
    const star = await screen.findByRole("button", { name: "Favorite: Alpha" });
    expect(star.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(star);
    fireEvent.click(screen.getByRole("button", { name: "Favorite: Beta" }));
    const favorites = await screen.findByRole("list", { name: "Favorites" });
    await waitFor(() => expect(within(favorites).getAllByRole("listitem")).toHaveLength(2));
    expect(
      screen.getByRole("button", { name: "Favorite: Alpha" }).getAttribute("aria-pressed"),
    ).toBe("true");

    const beta = within(favorites).getByRole("button", { name: "Beta" });
    fireEvent.keyDown(beta, { key: "ArrowUp", altKey: true });
    await waitFor(() =>
      expect(within(favorites).getAllByRole("button")[0]!.textContent).toBe("Beta"),
    );
    expect(screen.getByText("Beta moved to position 1.")).toBeTruthy();
    expect((await fake.transport.favoritesList()).map((f) => f.collectionId)).toEqual(["B", "A"]);

    fireEvent.keyDown(window, { key: "2", ctrlKey: true });
    expect(await screen.findByRole("tab", { name: /Alpha/ })).toBeTruthy();
  });

  it("retire sans supprimer, ou supprime après double confirmation", async () => {
    const fake = setup([
      collectionInfo("A", "Alpha"),
      collectionInfo("B", "Beta", { tags: ["unpushed"] }),
    ]);
    fireEvent.click(await screen.findByRole("button", { name: "Remove Alpha" }));
    let dialog = screen.getByRole("dialog", { name: /Remove “Alpha”/ });
    fireEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Alpha" })).toBeNull());
    expect(fake.calls).toContainEqual(["remove", "A", false]);

    fireEvent.click(screen.getByRole("button", { name: "Remove Beta" }));
    dialog = screen.getByRole("dialog", { name: /Remove “Beta”/ });
    fireEvent.click(within(dialog).getByLabelText("Also delete the folder from disk"));
    fireEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
    const confirm = await within(dialog).findByRole("button", { name: "Delete permanently" });
    expect(within(dialog).getByText(/never pushed/)).toBeTruthy();
    expect((confirm as HTMLButtonElement).disabled).toBe(true);
    fireEvent.input(within(dialog).getByLabelText(/to confirm/), { target: { value: "Beta" } });
    expect((confirm as HTMLButtonElement).disabled).toBe(false);
    fireEvent.click(confirm);
    await waitFor(() => expect(fake.calls).toContainEqual(["remove", "B", true]));
  });

  it("signale une collection introuvable et la relocalise", async () => {
    setup([collectionInfo("A", "Alpha", { missing: true })]);
    const open = await screen.findByRole("button", { name: "Alpha" });
    expect((open as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText("Folder not found")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Locate/ }));
    await waitFor(() => expect(screen.queryByText("Folder not found")).toBeNull());
    expect(screen.getByText("/picked/folder")).toBeTruthy();
  });

  it("exporte la liste dans un fichier", async () => {
    const fake = setup([collectionInfo("A", "Alpha")]);
    fireEvent.click(await screen.findByRole("button", { name: "Export list" }));
    expect(await screen.findByText("Collection list exported.")).toBeTruthy();
    expect(fake.calls).toContainEqual(["save", "u-fetch-collections.yaml", "- path: /a\n"]);
  });

  it("modifie étiquettes et archivage", async () => {
    setup([collectionInfo("A", "Alpha")]);
    fireEvent.click(await screen.findByRole("button", { name: "Edit Alpha" }));
    const dialog = screen.getByRole("dialog", { name: /Edit “Alpha”/ });
    fireEvent.input(within(dialog).getByLabelText(/Tags/), { target: { value: "web, , api" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(await within(list()).findByText("web")).toBeTruthy();
    expect(within(list()).getByText("api")).toBeTruthy();
  });
});
