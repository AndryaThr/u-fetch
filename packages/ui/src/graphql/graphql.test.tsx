import { CompletionContext, type CompletionResult } from "@codemirror/autocomplete";
import { EditorState } from "@codemirror/state";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { completion, graphqlLanguageSupport, stateExtensions } from "cm6-graphql";
import { buildSchema } from "graphql";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../App";
import type { IndexEntry } from "../bindings";
import {
  collectionInfo,
  fakeCollections,
  fakeRequests,
  fakeTransport,
  fakeTrees,
} from "../testing";
import { offsetOf } from "./GraphqlEditor";

afterEach(cleanup);

// Même schéma que le backend de test (tests/server/src/routes/graphql.js).
const SDL = `enum Category { BOOKS TOOLS CLOTHING }
type Product { id: ID! name: String! price: Float! category: Category! oldPrice: Float @deprecated(reason: "Utiliser price") }
type ProductEdge { node: Product! cursor: String }
type PageInfo { hasNextPage: Boolean! endCursor: String }
type ProductConnection { edges: [ProductEdge!]! pageInfo: PageInfo! }
input ProductInput { name: String! price: Float! category: Category! }
type Query { products(first: Int = 3, after: String): ProductConnection! categories: [Category!]! }
type Mutation { createProduct(input: ProductInput!): Product! }`;

/** Propositions de l'autocomplétion de cm6-graphql à la position `|` de `text`. */
async function suggest(text: string): Promise<string[]> {
  const pos = text.indexOf("|");
  const doc = text.replace("|", "");
  const state = EditorState.create({
    doc,
    selection: { anchor: pos },
    extensions: [graphqlLanguageSupport(), stateExtensions(buildSchema(SDL)), completion],
  });
  const sources = state.languageDataAt<
    (ctx: CompletionContext) => CompletionResult | null | Promise<CompletionResult | null>
  >("autocomplete", pos);
  const results = await Promise.all(
    sources.map((source) => source(new CompletionContext(state, pos, true))),
  );
  return results.flatMap((result) => result?.options.map((option) => option.label) ?? []);
}

describe("GraphQL (plan 20)", () => {
  it("l'autocomplétion propose champs, arguments et énumérations du schéma", async () => {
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
    const doc = EditorState.create({ doc: "query {\n  a\n}" }).doc;
    expect(offsetOf(doc, 2, 3)).toBe(10);
    expect(offsetOf(doc, 9, 99)).toBe(doc.length);
  });

  it("ouvre une requête GraphQL, souligne les problèmes et relie les erreurs", async () => {
    const entry: IndexEntry = {
      id: "G1",
      path: "collection/products.gql.yaml",
      kind: "graphql",
      name: "Produits",
      order: null,
      parent: null,
      method: "POST",
      url: "http://localhost/graphql",
    };
    const validated: unknown[] = [];
    const collections = fakeCollections([collectionInfo("C1", "Shop")]);
    const trees = fakeTrees({ C1: [entry] });
    const requests = fakeRequests({});
    const transport = fakeTransport({
      ...collections.transport,
      ...trees.transport,
      requestSend: requests.transport.requestSend,
      responseGraphql: async () => ({
        hasData: true,
        partial: true,
        errors: [{ message: "Champ instable", locations: [[1, 3]], path: ["products", "0"] }],
      }),
      requestRead: async () => ({
        format: 1,
        id: "G1",
        name: "Produits",
        url: "http://localhost/graphql",
        graphql: { query: "{ products { edges { node { color } } } }" },
      }),
      requestSave: async () => null,
      graphqlSchema: async () => SDL,
      graphqlValidate: async (_c, _p, _r, schema) => {
        validated.push(schema);
        return schema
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
          : [];
      },
    });
    render(() => <App transport={transport} />);
    fireEvent.click(await screen.findByRole("button", { name: "Shop" }));
    const tree = await screen.findByRole("tree", { name: "Items of Shop" });
    fireEvent.focus(tree);
    fireEvent.keyDown(tree, { key: "Enter" });
    const panel = await screen.findByRole("tabpanel", { name: "Query" }, { timeout: 5000 });
    fireEvent.click(
      await within(panel).findByRole("button", { name: "Load schema (introspection)" }),
    );
    expect(
      await within(panel).findByText("Schema loaded: completion and validation use it."),
    ).toBeTruthy();
    await waitFor(() => expect(validated.at(-1)).toBe(SDL), { timeout: 2000 });
    expect(
      await within(panel).findByText("type `Product` does not have a field `color`"),
    ).toBeTruthy();

    // Erreur de la réponse : position cliquable dans la requête, chemin affiché.
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(await within(panel).findByText("Partial response: data and errors.")).toBeTruthy();
    expect(within(panel).getByText("products.0", { exact: false })).toBeTruthy();
    fireEvent.click(within(panel).getByRole("button", { name: "Go to line 1, column 3" }));
  });
});
