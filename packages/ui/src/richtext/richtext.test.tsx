import { EditorView } from "@codemirror/view";
import { Editor } from "@tiptap/core";
import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { getUser, health, setup, stubLayout, users } from "../testApp";
import { entry, fakeTrees } from "../testing";
import { extensions } from "./schema";

stubLayout();

const DOCS = `Shop **API**. See [old name](#item:${health.id}) and [site](https://example.com/a).

[gone](#item:none) <script>alert(1)</script> ![pixel](https://evil.test/p.png)
`;

async function openCollection(docs: string) {
  const saved: unknown[][] = [];
  const context = setup({
    ...fakeTrees({
      C1: [users, getUser, health, entry("request", "Told", null, { docs: "First line" })],
    }).transport,
    folderDocs: async () => docs,
    folderDocsSave: async (...args) => {
      saved.push(args);
      return null;
    },
  });
  await context.user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
  return { ...context, saved };
}

describe("descriptions", () => {
  it("montre celle de la collection, ses citations à jour et rien de dangereux", async () => {
    const { user, container } = await openCollection(DOCS);
    // Le menu de l'arbre porte aussi ce nom : prendre celui du texte.
    await screen.findByText("API");
    const text = within(container.querySelector<HTMLElement>(".uf-prose")!);
    const cited = text.getByRole("button", { name: "Health" });
    expect(screen.queryByText("old name")).toBeNull();
    expect(screen.getByText("gone").tagName).toBe("SPAN");
    expect(container.querySelector("script, img[src^='http']")).toBeNull();
    await user.click(screen.getByRole("button", { name: "site" }));
    const dialog = await screen.findByRole("dialog", { name: /Open this link/ });
    within(dialog).getByText("https://example.com/a");
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await user.click(cited);
    await screen.findByRole("tab", { name: /Health/, selected: true });
  });

  it("se modifie aussi en markdown, et s'enregistre", async () => {
    const { user, saved } = await openCollection("");
    await user.click(await screen.findByRole("button", { name: "Add a description" }));
    await screen.findByRole("textbox", { name: "Description" });
    expect(screen.getByRole("toolbar", { name: "Formatting" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Markdown" }));
    const source = await screen.findByRole("textbox", { name: "Description" });
    const view = EditorView.findFromDOM(source)!;
    act(() => view.dispatch({ changes: { from: 0, insert: "# Title" } }));
    await waitFor(() => expect(saved).toEqual([["C1", null, "# Title"]]));
    await user.click(screen.getByRole("button", { name: "Done" }));
    await screen.findByRole("heading", { name: "Title" });
  });

  it("la première ligne est dans l'infobulle de l'arbre", async () => {
    await openCollection("");
    const item = await screen.findByRole("treeitem", { name: /Told/ });
    expect(item.title).toContain("First line");
  });

  it("un collage hostile ne garde que le texte et les liens sûrs", () => {
    const editor = new Editor({ element: null, extensions });
    editor.commands.setContent(
      `<style>p{color:red}</style><script>alert(1)</script>
       <p style="position:fixed" onclick="x()">Hello <img src="https://evil.test/p.png" onerror="x()">
       <a href="javascript:alert(1)">bad</a> <a href="https://ok.test">good</a></p>
       <iframe src="https://evil.test"></iframe><pre class="uf-raw">kept as code</pre>`,
    );
    const html = editor.getHTML();
    expect(html).not.toMatch(/script|style=|onclick|onerror|<img|iframe|javascript:/);
    expect(html).toContain('href="https://ok.test"');
    expect(html).not.toContain("uf-raw");
    editor.destroy();
  });
});
