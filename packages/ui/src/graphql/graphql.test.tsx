import { currentCompletions, startCompletion } from "@codemirror/autocomplete";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { screen, waitFor, within } from "@testing-library/react";
import { stateExtensions } from "cm6-graphql";
import { basicSetup } from "codemirror";
import { buildSchema } from "graphql";
import { describe, expect, it, vi } from "vitest";
import { file, health, openRequest, setup, stubLayout } from "../testApp";
import { axeViolations } from "../testing";
import type { Transport } from "../transport";
import type { GraphqlSelection } from "../bindings";
import { offsetOf } from "../editor/marks";
import { graphqlExtensions } from "./GraphqlEditor";

stubLayout();

// Même schéma que le backend de test (tests/server/src/routes/graphql.js).
const SDL = `enum Category { BOOKS TOOLS CLOTHING }
type Product { id: ID! name: String! price: Float! category: Category! oldPrice: Float @deprecated(reason: "Utiliser price") }
type ProductEdge { node: Product! cursor: String }
type PageInfo { hasNextPage: Boolean! endCursor: String }
type ProductConnection { edges: [ProductEdge!]! pageInfo: PageInfo! }
input ProductInput { name: String! price: Float! category: Category! }
type Query { products(first: Int = 3, after: String): ProductConnection! categories: [Category!]! }
type Mutation { createProduct(input: ProductInput!): Product! }`;

/** Propositions affichées par l'éditeur réel, avec ses extensions, à la position `|`. */
async function suggest(text: string): Promise<string[]> {
  const anchor = text.indexOf("|");
  const view = new EditorView({
    state: EditorState.create({
      doc: text.replace("|", ""),
      selection: { anchor },
      extensions: [basicSetup, stateExtensions(buildSchema(SDL)), graphqlExtensions],
    }),
  });
  try {
    startCompletion(view);
    await waitFor(() => expect(currentCompletions(view.state)).not.toEqual([]));
    return currentCompletions(view.state).map((option) => option.label);
  } finally {
    view.destroy();
  }
}

describe("GraphQL (plan 20)", () => {
  it("l'éditeur propose champs, arguments et énumérations du schéma", async () => {
    expect(await suggest("{ products { edges { node { | } } } }")).toEqual(
      expect.arrayContaining(["id", "name", "price", "category"]),
    );
    expect(await suggest("{ products(|) { pageInfo { hasNextPage } } }")).toEqual(
      expect.arrayContaining(["first", "after"]),
    );
    expect(await suggest("mutation { createProduct(input: { category: | }) { id } }")).toEqual(
      expect.arrayContaining(["BOOKS", "TOOLS", "CLOTHING"]),
    );
  });

  it("convertit une position ligne/colonne en décalage borné", () => {
    const { doc } = EditorState.create({ doc: "query {\n  a\n}" });
    expect(offsetOf(doc, 2, 3)).toBe(10);
    expect(offsetOf(doc, 9, 99)).toBe(doc.length);
  });

  it("charge le schéma, signale les problèmes et relie les erreurs de la réponse", async () => {
    const graphqlValidate = vi
      .fn<Transport["graphqlValidate"]>()
      .mockImplementation(async (_collectionId, _path, _request, schema) =>
        schema
          ? [
              {
                source: "query",
                line: 1,
                column: 29,
                endLine: 1,
                endColumn: 34,
                message: "type `Product` does not have a field `color`",
              },
            ]
          : [],
      );
    const graphqlSaveSchema = vi
      .fn<Transport["graphqlSaveSchema"]>()
      .mockResolvedValue("specs/Health.graphql");
    const { method: _method, ...base } = file("Health") as Record<string, never>;
    const context = setup({
      requestRead: async () => ({
        ...base,
        graphql: { query: "{ products { edges { node { color } } } }" },
      }),
      graphqlSchema: async () => SDL,
      graphqlValidate,
      graphqlSaveSchema,
      responseGraphql: async () => ({
        hasData: true,
        partial: true,
        errors: [{ message: "Champ instable", locations: [[1, 3]], path: ["products", "0"] }],
      }),
    });
    const { user, requests, container } = context;
    await openRequest(context);
    const panel = screen.getByRole("tabpanel", { name: "Query" });
    await user.click(
      await within(panel).findByRole("button", { name: "Load schema (introspection)" }),
    );
    await within(panel).findByText("type `Product` does not have a field `color`");
    expect(graphqlValidate.mock.lastCall?.[3]).toBe(SDL);

    await user.click(screen.getByRole("button", { name: "Send" }));
    await within(panel).findByText("Partial response: data and errors.");
    expect(within(panel).getByText("products.0", { exact: false })).toBeTruthy();
    await user.click(within(panel).getByRole("button", { name: "Go to line 1, column 3" }));
    expect(document.activeElement).toBe(
      within(panel).getByRole("textbox", { name: "GraphQL query" }),
    );
    expect(await axeViolations(container)).toEqual([]);

    // Le schéma enregistré devient celui de la requête, sans être relu.
    await user.click(within(panel).getByRole("button", { name: /^Save schema/ }));
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({ schema: "specs/Health.graphql" }),
    );
    expect(graphqlSaveSchema).toHaveBeenCalledWith("C1", "Health", SDL);
  });
});

/** Ouvre une requête GraphQL dont le schéma est déjà chargé. */
async function openGraphql(fields: Record<string, unknown>, overrides: Partial<Transport> = {}) {
  const { method: _method, ...base } = file("Health") as Record<string, never>;
  const context = setup({
    requestRead: async () => ({ ...base, schema: "specs/shop.graphql", ...fields }) as never,
    graphqlSchema: async () => SDL,
    ...overrides,
  });
  await openRequest(context);
  return { ...context, panel: await screen.findByRole("tabpanel", { name: "Query" }) };
}

describe("GraphQL avancé (plan 45)", () => {
  it("le constructeur suit le texte, et le texte suit le constructeur", async () => {
    // Le cœur lit et écrit le texte (testé en Rust) : ici, un texte par état.
    const read = (query: string): GraphqlSelection | null =>
      query.includes("}")
        ? {
            kind: "query",
            name: null,
            fields: [
              ...(query.includes("products") ? [{ path: ["products"], arguments: [] }] : []),
              ...(query.includes("categories") ? [{ path: ["categories"], arguments: [] }] : []),
            ],
          }
        : null;
    const graphqlEdit = vi.fn<Transport["graphqlEdit"]>(async () => "{ products categories }");
    const { user, panel, requests, container } = await openGraphql(
      { graphql: { query: "{ products }" } },
      { graphqlSelection: async (query) => read(query), graphqlEdit },
    );
    const button = within(panel).getByRole("button", { name: "Builder" });
    await waitFor(() => expect(button).toHaveProperty("disabled", false));
    await user.click(button);
    const builder = within(panel).getByRole("region", { name: "Builder" });
    const box = (name: string) => within(builder).getByRole<HTMLInputElement>("checkbox", { name });
    await waitFor(() => expect(box("products").checked).toBe(true));
    expect(box("categories").checked).toBe(false);

    await user.click(box("categories"));
    await waitFor(() => expect(box("categories").checked).toBe(true));
    expect(graphqlEdit.mock.lastCall?.[1]).toBe("{ products }");
    expect(graphqlEdit.mock.lastCall?.[3]).toMatchObject({ path: ["categories"], on: true });
    const editor = within(panel).getByRole("textbox", { name: "GraphQL query" });
    expect(editor.textContent).toContain("{ products categories }");
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        graphql: { query: "{ products categories }" },
      }),
    );
    expect(await axeViolations(container)).toEqual([]);

    // Un texte inachevé bloque les cases au lieu d'être écrasé.
    const view = EditorView.findFromDOM(editor)!;
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: "{ products {" } });
    await within(builder).findByText(/syntax error/);
    expect(box("products").disabled).toBe(true);
  });

  it("l'explorateur cherche un champ et suit les types", async () => {
    const { user, panel, container } = await openGraphql({ graphql: { query: "{ categories }" } });
    const button = within(panel).getByRole("button", { name: "Schema" });
    await waitFor(() => expect(button).toHaveProperty("disabled", false));
    await user.click(button);
    const explorer = within(panel).getByRole("region", { name: "Schema" });
    await user.type(
      within(explorer).getByRole("searchbox", { name: "Search types and fields" }),
      "oldPrice",
    );
    await user.click(await within(explorer).findByRole("button", { name: "Product.oldPrice" }));
    expect(within(explorer).getByText("Deprecated: Utiliser price")).toBeTruthy();
    expect(await axeViolations(container)).toEqual([]);
    await user.click(within(explorer).getByRole("button", { name: "Category!" }));
    expect(within(explorer).getByText("CLOTHING")).toBeTruthy();
  });

  it("enregistre les options et les fichiers de l'envoi", async () => {
    const { user, panel, requests } = await openGraphql({ graphql: { query: "{ categories }" } });
    await user.click(within(panel).getByRole("button", { name: "Options" }));
    await user.selectOptions(
      within(panel).getByRole("combobox", { name: /Persisted query/ }),
      "Yes",
    );
    await user.click(within(panel).getByRole("button", { name: "Add a file" }));
    await user.type(
      within(panel).getByRole("combobox", { name: "File in the collection" }),
      "photo.png",
    );
    await user.selectOptions(
      within(panel).getByRole("combobox", { name: "Transport" }),
      "multipart",
    );
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        transport: "multipart",
        graphql: { persistedQuery: true, files: [{ variable: "file", src: "photo.png" }] },
      }),
    );
  });

  it("une subscription s'ouvre comme une session", async () => {
    const { panel } = await openGraphql({
      transport: "ws",
      graphql: { query: "subscription { ticks }" },
    });
    expect(within(panel).getByRole("textbox", { name: "GraphQL query" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Connect" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Send" })).toBeNull();
  });
});
