import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();
const post = (payload, init = {}) =>
  t.json("/graphql", {
    method: "POST",
    headers: { "content-type": "application/json", ...init.headers },
    body: JSON.stringify(payload),
  });

describe("backend GraphQL (plan 20)", () => {
  it("pagine les produits et renvoie catégories/enum", async () => {
    const page = await post({
      query:
        "query Products($first: Int!, $after: String) { products(first: $first, after: $after) { edges { node { id name price } } pageInfo { hasNextPage endCursor } } }",
      variables: { first: 2, after: null },
    });
    assert.equal(page.status, 200);
    assert.equal(page.body.data.products.edges.length, 2);
    assert.equal(page.body.data.products.edges[0].node.id, "p1");
    assert.equal(page.body.data.products.pageInfo.hasNextPage, true);
    const page2 = await post({
      query:
        "query P($first: Int, $after: String) { products(first: $first, after: $after) { edges { node { id } } pageInfo { hasNextPage } } }",
      variables: { first: 2, after: "cursor:2" },
    });
    assert.equal(page2.body.data.products.edges[0].node.id, "p3");
    const categories = await post({ query: "query { categories }" });
    assert.deepEqual(categories.body.data.categories, ["BOOKS", "TOOLS", "CLOTHING"]);
  });

  it("mutation createProduct et lecture GET", async () => {
    const created = await post({
      query:
        "mutation CreateProduct($input: ProductInput!) { createProduct(input: $input) { id name price } }",
      variables: { input: { name: "Nouveau", price: 42, category: "TOOLS" } },
    });
    assert.equal(created.body.data.createProduct.name, "Nouveau");
    assert.equal(created.body.errors, undefined);
    const get = await t.json(`/graphql?query=${encodeURIComponent("{ categories }")}`);
    assert.equal(get.status, 200);
    assert.equal(get.body.data.categories.length, 3);
  });

  it("erreur partielle avec locations et path", async () => {
    const partial = await post({ query: "query { flaky { id } }" });
    assert.equal(partial.status, 200);
    assert.ok(partial.body.data.flaky);
    assert.equal(partial.body.errors[0].path[0], "flaky");
    assert.equal(partial.body.errors[0].locations[0].line, 3);
  });

  it("introspection protégée par Bearer", async () => {
    assert.equal((await post({ query: "{ __schema { types { name } } }" })).status, 401);
    const ok = await post(
      { query: "{ __schema { queryType { name } } }" },
      { headers: { authorization: "Bearer test-graphql-admin" } },
    );
    assert.equal(ok.status, 200);
    assert.equal(ok.body.data.__schema.queryType.name, "Query");
  });

  it("introspection complète : champs, arguments, énumérations, dépréciation", async () => {
    const ok = await post(
      { query: "query IntrospectionQuery { __schema { types { name } } }" },
      { headers: { authorization: "Bearer test-graphql-admin" } },
    );
    const types = ok.body.data.__schema.types;
    const query = types.find((type) => type.name === "Query");
    const products = query.fields.find((field) => field.name === "products");
    assert.deepEqual(
      products.args.map((arg) => [arg.name, arg.defaultValue]),
      [
        ["first", "3"],
        ["after", null],
      ],
    );
    assert.equal(products.type.kind, "NON_NULL");
    assert.equal(products.type.ofType.name, "ProductConnection");
    const category = types.find((type) => type.name === "Category");
    assert.equal(category.kind, "ENUM");
    assert.deepEqual(
      category.enumValues.map((value) => value.name),
      ["BOOKS", "TOOLS", "CLOTHING"],
    );
    const product = types.find((type) => type.name === "Product");
    const old = product.fields.find((field) => field.name === "oldPrice");
    assert.equal(old.isDeprecated, true);
    const input = types.find((type) => type.name === "ProductInput");
    assert.equal(input.kind, "INPUT_OBJECT");
    assert.equal(input.inputFields.length, 3);
    assert.equal(ok.body.data.__schema.mutationType.name, "Mutation");
  });
});
