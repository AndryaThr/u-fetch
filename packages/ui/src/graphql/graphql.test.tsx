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
import { graphqlExtensions, offsetOf } from "./GraphqlEditor";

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
