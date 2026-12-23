import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { FileEdit, ReplacePreview } from "../bindings";
import { axeViolations } from "../testing";
import { setup, stubLayout } from "../testApp";
import type { Transport } from "../transport";

stubLayout();

const edits: FileEdit[] = [
  {
    collectionId: "C1",
    path: "collection/health.req.yaml",
    count: 2,
    before: ["name: old", "url: https://old.test/health"],
    after: ["name: new", "url: https://new.test/health"],
  },
  {
    collectionId: "C1",
    path: "collection/users.req.yaml",
    count: 1,
    before: ["name: old users"],
    after: ["name: new users"],
  },
];

function preview(overrides: Partial<ReplacePreview> = {}): ReplacePreview {
  return { id: 7, edits, skipped: [], ...overrides };
}

async function openSearch() {
  const context = setup(contextOverrides);
  const { user } = context;
  await user.keyboard("{Control>}{Shift>}f{/Shift}{/Control}");
  const search = await within(screen.getByRole("main")).findByRole("searchbox");
  await user.type(search, "old");
  await user.click(screen.getByRole("button", { name: "Replace" }));
  await user.type(screen.getByRole("textbox", { name: "Replace with" }), "new");
  return context;
}

let contextOverrides: Partial<Transport> = {};

describe("recherche-remplacement (plan 12, P2)", () => {
  it("affiche l'aperçu, sélectionne, applique puis annule", async () => {
    const searchReplacePlan = vi.fn<Transport["searchReplacePlan"]>(async () => preview());
    const searchReplaceApply = vi.fn<Transport["searchReplaceApply"]>(async (_id, selected) => ({
      files: selected.length,
      count: selected.reduce((sum, index) => sum + edits[index]!.count, 0),
    }));
    const searchReplaceUndo = vi.fn<Transport["searchReplaceUndo"]>(async () => ({
      files: 1,
      count: 1,
    }));
    contextOverrides = { searchReplacePlan, searchReplaceApply, searchReplaceUndo };
    const { user, container } = await openSearch();
    await user.click(screen.getByRole("button", { name: "Preview" }));
    const region = await screen.findByRole("region", { name: "Replacement preview" });
    expect(searchReplacePlan).toHaveBeenCalledWith("old", "new", false, null);
    expect(within(region).getByText("2 files · 3 replacements")).toBeTruthy();
    expect(region.textContent).toContain("https://old.test/health");
    expect(region.textContent).toContain("https://new.test/health");
    expect(await axeViolations(container)).toEqual([]);

    const boxes = () => within(region).getAllByRole("checkbox");
    expect(boxes()).toHaveLength(2);
    expect(boxes().every((box) => (box as HTMLInputElement).checked)).toBe(true);
    await user.click(within(region).getByRole("button", { name: "None" }));
    expect(boxes().some((box) => (box as HTMLInputElement).checked)).toBe(false);
    expect(
      (within(region).getByRole("button", { name: "Replace selected" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
    await user.click(within(region).getByRole("button", { name: "Select all" }));
    await user.click(boxes()[0]!);
    await user.click(within(region).getByRole("button", { name: "Replace selected" }));
    expect(searchReplaceApply).toHaveBeenCalledWith(7, [1]);
    expect(await screen.findByText("Changed 1 files · 1 replacements.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(searchReplaceUndo).toHaveBeenCalledOnce();
    expect(await screen.findByText("Restored 1 files.")).toBeTruthy();
    expect(screen.queryByRole("region", { name: "Replacement preview" })).toBeNull();
  });

  it("passe l'expression régulière, montre les fichiers écartés et masque un aperçu périmé", async () => {
    const searchReplacePlan = vi.fn<Transport["searchReplacePlan"]>(async () =>
      preview({
        edits: [edits[1]!],
        skipped: [
          {
            collectionId: "C1",
            path: "collection/broken.req.yaml",
            error: { code: "yaml-syntax", args: { line: 1, column: 1, message: "x" } },
          },
        ],
      }),
    );
    contextOverrides = { searchReplacePlan };
    const { user } = await openSearch();
    await user.click(screen.getByRole("checkbox", { name: "Regular expression" }));
    await user.clear(screen.getByRole("textbox", { name: "Replace with" }));
    await user.type(screen.getByRole("textbox", { name: "Replace with" }), "$1");
    await user.click(screen.getByRole("button", { name: "Preview" }));
    await screen.findByRole("region", { name: "Replacement preview" });
    expect(searchReplacePlan).toHaveBeenCalledWith("old", "$1", true, null);
    expect(screen.getByText("1 file skipped")).toBeTruthy();
    expect(screen.getByText(/collection\/broken\.req\.yaml/)).toBeTruthy();
    // Une saisie différente périme l'aperçu affiché.
    await user.type(screen.getByRole("searchbox"), "s");
    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "Replacement preview" })).toBeNull(),
    );
  });

  it("trace une erreur du cœur, traduite", async () => {
    const searchReplacePlan = vi.fn<Transport["searchReplacePlan"]>(async () => {
      throw { code: "replace-regex-invalid", args: { message: "unclosed group" } };
    });
    contextOverrides = { searchReplacePlan };
    const { user } = await openSearch();
    await user.click(screen.getByRole("button", { name: "Preview" }));
    expect(await screen.findByRole("alert")).toHaveProperty(
      "textContent",
      "Invalid regular expression: unclosed group",
    );
  });
});
