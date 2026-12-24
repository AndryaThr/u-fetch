import { json } from "@codemirror/lang-json";
import { EditorState } from "@codemirror/state";
import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { SpecChange, SpecDiagnostic } from "../bindings";
import { axeViolations, fakeTrees } from "../testing";
import { getUser, setup, stubLayout, users } from "../testApp";
import type { Transport } from "../transport";
import { jsonPlace, yamlPlace } from "./paths";

stubLayout();

/** `|` marque le curseur. */
const at = (text: string) => {
  const pos = text.indexOf("|");
  return { pos, doc: text.replace("|", "") };
};
const inYaml = (text: string) => {
  const { pos, doc } = at(text);
  return yamlPlace(EditorState.create({ doc }), pos);
};
const inJson = (text: string) => {
  const { pos, doc } = at(text);
  return jsonPlace(EditorState.create({ doc, extensions: json() }), pos);
};

describe("endroit du curseur", () => {
  it("suit l'indentation d'un YAML incomplet", () => {
    expect(inYaml("ope|")).toEqual({ path: [], value: undefined });
    expect(inYaml("info:\n  title: x\n  ve|")).toEqual({ path: ["info"], value: undefined });
    const get = "paths:\n  /a/{id}:\n    get:\n";
    expect(inYaml(`${get}      sum|`).path).toEqual(["paths", "/a/{id}", "get"]);
    const list = `${get}      parameters:\n        - name: id\n          `;
    const item = ["paths", "/a/{id}", "get", "parameters", "0"];
    expect(inYaml(`${list}i|`).path).toEqual(item);
    expect(inYaml(`${get}      parameters:\n      - na|`).path).toEqual(item);
    expect(inYaml(`${get}      parameters:\n      - name: id\n      - na|`).path).toEqual(item);
    expect(inYaml("a:\n  b:\n    $ref: '#/|")).toEqual({ path: ["a", "b"], value: "$ref" });
  });

  it("suit l'arbre d'un JSON", () => {
    expect(inJson('{ "info": { "ti|" } }')).toMatchObject({ path: ["info"], value: undefined });
    expect(inJson('{ "a": [ { "b": 1, "c|": 2 } ] }').path).toEqual(["a", "0"]);
    expect(inJson('{ "a": { "$ref": "#/|" } }')).toEqual({ path: ["a"], value: "$ref" });
  });
});

const remark: SpecDiagnostic = {
  code: "required",
  args: { name: "version" },
  level: "error",
  pointer: "/info",
  line: 2,
  column: 1,
};
const text = "openapi: 3.1.0\ninfo:\n  title: Shop\npaths: {}\n";
const linked: Partial<Transport> = {
  specList: async () => ({
    links: [{ folder: null, name: "Shop", path: "specs/shop.yaml", missing: false }],
    files: [{ path: "specs/shop.yaml", format: "openapi", version: "3.1.0" }],
  }),
  specRead: async () => text,
};

async function openSpecs(overrides: Partial<Transport>) {
  const context = setup({ ...fakeTrees({ C1: [users, getUser] }).transport, ...overrides });
  const { user } = context;
  await user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
  await user.click(await screen.findByRole("button", { name: "Specifications" }));
  // L'écran est chargé à la demande.
  const dialog = await screen.findByRole("dialog", {}, { timeout: 10_000 });
  return { ...context, dialog };
}

describe("spécifications", () => {
  it("relit le texte et l'enregistre", async () => {
    const specCheck = vi.fn<Transport["specCheck"]>().mockResolvedValue({
      diagnostics: [remark],
      outline: [
        {
          kind: "schema",
          name: "Product",
          method: null,
          detail: null,
          pointer: "/components/schemas/Product",
          line: 1,
        },
      ],
    });
    const specSave = vi.fn<Transport["specSave"]>().mockResolvedValue(null);
    const { user, dialog } = await openSpecs({ ...linked, specCheck, specSave });
    expect(await within(dialog).findByText("“version” is missing.")).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Product" })).toBeTruthy();
    const save = within(dialog).getByRole<HTMLButtonElement>("button", {
      name: "Save the specification",
    });
    expect(save.disabled).toBe(true);
    const editor = within(dialog).getByRole("textbox", { name: "Text of specs/shop.yaml" });
    await user.click(editor);
    await user.keyboard("#");
    await waitFor(() => expect(save.disabled).toBe(false));
    await user.click(save);
    await waitFor(() => expect(specSave.mock.lastCall?.[1]).toBe("specs/shop.yaml"));
    expect(specSave.mock.lastCall?.[2]).toContain("#");
    expect(await axeViolations(dialog)).toEqual([]);
  });

  it("applique les changements cochés, et montre ceux gardés", async () => {
    const change = (key: string, extra: Partial<SpecChange>): SpecChange => ({
      key,
      kind: "modified",
      name: key,
      method: "GET",
      route: `/${key}`,
      path: `collection/${key}.req.yaml`,
      fields: [],
      kept: [],
      suggested: true,
      ...extra,
    });
    const field = {
      path: "docs",
      field: "docs",
      name: null,
      rest: "",
      kind: "modified" as const,
      before: "ici",
      after: "là",
      patch: null,
      additions: 0,
      deletions: 0,
    };
    const specSyncApply = vi
      .fn<Transport["specSyncApply"]>()
      .mockResolvedValue({ added: 0, modified: 1, removed: 0 });
    const specUpdate = vi.fn<Transport["specUpdate"]>().mockResolvedValue({
      path: "specs/shop.yaml",
      text: "neuf",
      exists: true,
      changes: [field],
      ignored: [{ location: "/a", code: "lost-scripts", args: {} }],
    });
    const specSave = vi.fn<Transport["specSave"]>().mockResolvedValue(null);
    const { user, dialog } = await openSpecs({
      ...linked,
      specSyncApply,
      specUpdate,
      specSave,
      specSyncPreview: async () => [
        change("a", { kept: [field] }),
        change("b", { kind: "removed" }),
        change("c", { kind: "added", path: null, suggested: false }),
      ],
    });
    await user.click(await within(dialog).findByRole("tab", { name: "Synchronize" }));
    const list = await within(dialog).findByRole("list", {
      name: "Changes from the specification",
    });
    await waitFor(() => expect(within(list).getAllByRole("checkbox")).toHaveLength(3));
    expect(within(list).getByText("This request was deleted here.")).toBeTruthy();
    expect(within(list).getByText(/the value from here stays/)).toBeTruthy();
    await user.click(within(list).getByRole("checkbox", { name: /\/b/ }));
    await user.click(within(dialog).getByRole("button", { name: "Apply 1 change" }));
    await waitFor(() => expect(specSyncApply).toHaveBeenCalledWith("C1", null, ["a"]));
    expect(await within(dialog).findByText("Added: 0, changed: 1, removed: 0.")).toBeTruthy();

    await user.click(
      within(dialog).getByRole("button", { name: "Compare with the specification" }),
    );
    expect(await within(dialog).findByText(/does not keep these scripts/)).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Write specs/shop.yaml" }));
    await waitFor(() => expect(specSave).toHaveBeenCalledWith("C1", "specs/shop.yaml", "neuf"));
    expect(await axeViolations(dialog)).toEqual([]);
  });

  it("écrit une première spécification d'après la collection", async () => {
    const specLink = vi.fn<Transport["specLink"]>().mockResolvedValue(null);
    const { user, dialog } = await openSpecs({ specLink });
    await user.click(await within(dialog).findByRole("button", { name: /Create from/ }));
    await waitFor(() => expect(specLink).toHaveBeenCalledWith("C1", null, "specs/shop.yaml"));
  });
});
