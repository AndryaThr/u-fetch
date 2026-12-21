import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../App";
import {
  collectionInfo,
  entry,
  fakeCollections,
  fakeRequests,
  fakeTransport,
  fakeTrees,
  importSummary,
} from "../testing";

afterEach(cleanup);

describe("import et export (plan 22)", () => {
  it("prévisualise un texte collé puis l'importe dans la collection ouverte", async () => {
    const applied: [string | null, string | null][] = [];
    const pasted: string[] = [];
    const collections = fakeCollections([collectionInfo("C1", "Shop")]);
    const transport = fakeTransport({
      ...collections.transport,
      ...fakeTrees({ C1: [] }).transport,
      importText: async (_name, text) => {
        pasted.push(text);
        return importSummary();
      },
      importApply: async (collectionId, parent) => {
        applied.push([collectionId, parent]);
        return { collection: null, folder: "collection/imported/_folder.yaml" };
      },
    });
    render(() => <App transport={transport} />);
    fireEvent.click(await screen.findByRole("button", { name: "Shop" }));
    fireEvent.click(await screen.findByRole("button", { name: "Import…" }));
    const dialog = await screen.findByRole("dialog", { name: "Import" });
    const area = within(dialog).getByLabelText(/Paste a cURL command/);
    fireEvent.input(area, { target: { value: '{"info":{}}' } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Preview" }));

    expect(await within(dialog).findByText("Imported")).toBeTruthy();
    expect(pasted).toEqual(['{"info":{}}']);
    expect(within(dialog).getByText(/format: Postman collection/)).toBeTruthy();
    expect(within(dialog).getByText("2 requests, 1 environments, 0 files")).toBeTruthy();
    expect(within(dialog).getByText("List users")).toBeTruthy();
    expect(within(dialog).getByText(/scripts kept for export, not run/)).toBeTruthy();
    expect(within(dialog).getByText(/body mode “x” not supported/)).toBeTruthy();
    expect(within(dialog).getByText(/1 secret values will be stored/)).toBeTruthy();
    // Destination par défaut : la collection ouverte.
    const into = within(dialog).getByLabelText("This collection (new folder)") as HTMLInputElement;
    expect(into.checked).toBe(true);
    fireEvent.click(within(dialog).getByRole("button", { name: "Import" }));
    await waitFor(() => expect(applied).toEqual([["C1", null]]));
    expect(await screen.findByText("Imported into Shop.")).toBeTruthy();
  });

  it("importe un fichier en nouvelle collection depuis l'accueil, et exporte en Postman", async () => {
    const created = collectionInfo("C2", "Imported");
    const collections = fakeCollections([collectionInfo("C1", "Shop"), created]);
    const exported: [string, string | null][] = [];
    const transport = fakeTransport({
      ...collections.transport,
      ...fakeTrees({ C1: [], C2: [] }).transport,
      importPickFile: async () => importSummary({ ignored: [] }),
      importApply: async (collectionId) => {
        expect(collectionId).toBeNull();
        return { collection: { collection: created, warnings: [] }, folder: null };
      },
      exportPostman: async (collectionId, folder) => {
        exported.push([collectionId, folder]);
        return true;
      },
    });
    render(() => <App transport={transport} />);
    fireEvent.click(await screen.findByRole("button", { name: "Import…" }));
    const dialog = await screen.findByRole("dialog", { name: "Import" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Choose a file…" }));
    expect(await within(dialog).findByText("Imported")).toBeTruthy();
    expect(within(dialog).queryByText(/Not imported/)).toBeNull();
    expect(within(dialog).queryByRole("radio")).toBeNull();
    fireEvent.click(within(dialog).getByRole("button", { name: "Import" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Import" })).toBeNull());

    fireEvent.click(await screen.findByRole("button", { name: "Export (Postman)" }));
    await waitFor(() => expect(exported).toEqual([["C2", null]]));
    expect(await screen.findByText("Collection exported.")).toBeTruthy();
  });

  it("remplit la requête quand on colle une commande cURL dans la barre d'URL", async () => {
    const path = "collection/a.req.yaml";
    const item = entry("request", "A", null, { id: "R1", path });
    const requests = fakeRequests({
      [path]: { format: 1, id: "R1", name: "A", method: "GET", url: "" },
    });
    const collections = fakeCollections([collectionInfo("C1", "Shop")]);
    const transport = fakeTransport({
      ...collections.transport,
      ...fakeTrees({ C1: [item] }).transport,
      ...requests.transport,
      curlToRequest: async (text) => {
        expect(text).toContain("curl");
        return {
          format: 1,
          id: "X",
          name: "users",
          method: "POST",
          url: "https://h.test/users?x=1",
          headers: [{ name: "Content-Type", value: "application/json", enabled: true }],
          body: { type: "json", content: '{"a":1}' },
        };
      },
    });
    render(() => <App transport={transport} />);
    fireEvent.click(await screen.findByRole("button", { name: "Shop" }));
    const tree = await screen.findByRole("tree", { name: "Items of Shop" });
    fireEvent.focus(tree);
    fireEvent.keyDown(tree, { key: "Enter" });
    const url = (await screen.findByLabelText("URL")) as HTMLInputElement;
    const event = new Event("paste", { bubbles: true, cancelable: true }) as ClipboardEvent;
    Object.defineProperty(event, "clipboardData", {
      value: { getData: () => "curl -X POST https://h.test/users?x=1 -d '{\"a\":1}'" },
    });
    url.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    await waitFor(() => expect(url.value).toBe("https://h.test/users?x=1"));
    // Le nom et l'identifiant de la requête ouverte ne changent pas.
    await waitFor(() => {
      const saved = requests.calls.filter((c) => c[0] === "save").at(-1);
      expect(saved?.[3]).toMatchObject({ id: "R1", name: "A", method: "POST" });
    });
  });
});
