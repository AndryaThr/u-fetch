import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { describe, it } from "node:test";
import { WebSocket } from "ws";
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

describe("GraphQL avancé (plan 45)", () => {
  const socket = (path, protocols) => new WebSocket(t.url.replace("http", "ws") + path, protocols);
  /** Joue une opération et rend tous les messages reçus, puis le code de fermeture. */
  const talk = (path, protocols, first, init) =>
    new Promise((resolve, reject) => {
      const client = socket(path, protocols);
      const seen = [];
      client.on("open", () =>
        client.send(JSON.stringify({ type: "connection_init", payload: init })),
      );
      client.on("message", (data) => {
        const message = JSON.parse(data.toString());
        seen.push(message);
        if (message.type === "connection_ack") client.send(JSON.stringify(first));
        if (message.type === "complete") client.close(1000);
      });
      client.on("close", (code) => resolve({ seen, code, protocol: client.protocol }));
      client.on("error", reject);
    });
  const ticks = { query: "subscription { ticks(count: 3, interval: 0) { n } }" };

  it("subscriptions des deux protocoles WebSocket", async () => {
    const both = ["graphql-transport-ws", "graphql-ws"];
    const modern = await talk("/graphql", both, { id: "1", type: "subscribe", payload: ticks });
    assert.equal(modern.protocol, "graphql-transport-ws");
    assert.deepEqual(
      modern.seen.map((m) => m.type),
      ["connection_ack", "next", "next", "next", "complete"],
    );
    assert.equal(modern.seen[3].payload.data.ticks.n, 3);
    const legacy = await talk("/graphql?legacy=1", both, {
      id: "1",
      type: "start",
      payload: ticks,
    });
    assert.equal(legacy.protocol, "graphql-ws");
    assert.equal(legacy.seen.filter((m) => m.type === "data").length, 3);
    const refused = await talk("/graphql?token=t", both, {}, { token: "faux" });
    assert.equal(refused.code, 4403);
  });

  it("subscription en SSE", async () => {
    const response = await fetch(`${t.url}/graphql`, {
      method: "POST",
      headers: { "content-type": "application/json", accept: "text/event-stream" },
      body: JSON.stringify(ticks),
    });
    const text = await response.text();
    assert.equal(text.match(/^event: next$/gm).length, 3);
    assert.match(text, /event: complete/);
  });

  it("upload multipart", async () => {
    const form = new FormData();
    const query = "mutation ($file: Upload!) { uploadPhoto(file: $file) { name size } }";
    form.set("operations", JSON.stringify({ query, variables: { file: null, note: "n" } }));
    form.set("map", '{"0":["variables.file"]}');
    form.set("0", new Blob(["abc"], { type: "image/png" }), "a.png");
    const { status, body } = await t.json("/graphql", { method: "POST", body: form });
    assert.equal(status, 200);
    assert.equal(body.data.uploadPhoto.name, "a.png");
    assert.equal(body.data.uploadPhoto.size, 3);
    assert.equal(body.data.uploadPhoto.note, "n");
  });

  it("requêtes persistées et lots", async () => {
    const query = `query Persisted${Date.now()} { categories }`;
    const sha256Hash = createHash("sha256").update(query).digest("hex");
    const extensions = { persistedQuery: { version: 1, sha256Hash } };
    assert.equal((await post({ extensions })).body.errors[0].message, "PersistedQueryNotFound");
    assert.equal((await post({ query, extensions })).body.data.categories.length, 3);
    assert.equal((await post({ extensions })).body.data.categories.length, 3);
    const batch = await post([{ query: "{ categories }" }, { query: "{ nope }" }]);
    assert.equal(batch.body.length, 2);
    assert.equal(batch.body[1].errors.length, 1);
  });

  it("@defer en multipart/mixed", async () => {
    for (const spec of ["", "?spec=2023"]) {
      const response = await fetch(`${t.url}/graphql${spec}`, {
        method: "POST",
        headers: { "content-type": "application/json", accept: "multipart/mixed" },
        body: JSON.stringify({ query: "{ product { id ... @defer { name } } }" }),
      });
      assert.match(response.headers.get("content-type"), /^multipart\/mixed/);
      const parts = (await response.text()).split("\r\n---").slice(1);
      assert.equal(parts.length, 3);
      assert.ok(parts.at(-1).startsWith("--"));
    }
  });
});
