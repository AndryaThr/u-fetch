import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();

async function token() {
  const { body } = await t.json("/auth/login", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ username: "demo", password: "demo" }),
  });
  return { authorization: `Bearer ${body.token}`, "content-type": "application/json" };
}

describe("CRUD /products/:id (plan 26)", () => {
  it("exige un Bearer et sert le catalogue déterministe", async () => {
    assert.equal((await t.fetch("/products/1")).status, 401);
    const headers = await token();
    const { status, body } = await t.json("/products/1", { headers });
    assert.equal(status, 200);
    assert.equal(body.id, 1);
    assert.match(body.sku, /^SKU-000001$/);
    assert.equal((await t.fetch("/products/999999", { headers })).status, 404);
  });

  it("crée, remplace, modifie et supprime un produit", async () => {
    const headers = await token();
    const create = await t.json("/products", {
      method: "POST",
      headers,
      body: JSON.stringify({ name: "Clavier", price: 49.9, stock: 3 }),
    });
    assert.equal(create.status, 201);
    const id = create.body.id;
    assert.equal(create.body.name, "Clavier");
    assert.equal(create.headers.get("location"), `/products/${id}`);

    const put = await t.json(`/products/${id}`, {
      method: "PUT",
      headers,
      body: JSON.stringify({ name: "Clavier TKL", price: 59, stock: 2 }),
    });
    assert.equal(put.status, 200);
    assert.equal(put.body.name, "Clavier TKL");

    const patch = await t.json(`/products/${id}`, {
      method: "PATCH",
      headers,
      body: JSON.stringify({ price: 62 }),
    });
    assert.equal(patch.status, 200);
    assert.equal(patch.body.name, "Clavier TKL");
    assert.equal(patch.body.price, 62);

    assert.equal((await t.fetch(`/products/${id}`, { method: "DELETE", headers })).status, 204);
    assert.equal((await t.fetch(`/products/${id}`, { headers })).status, 404);
  });

  it("renvoie 422 avec le détail des champs invalides", async () => {
    const headers = await token();
    const bad = await t.json("/products", {
      method: "POST",
      headers,
      body: JSON.stringify({ name: "", price: -1, stock: 1.5 }),
    });
    assert.equal(bad.status, 422);
    assert.equal(bad.body.error.code, "validation-failed");
    assert.deepEqual(bad.body.details.map((error) => error.field).sort(), [
      "name",
      "price",
      "stock",
    ]);
    const malformed = await t.json("/products", { method: "POST", headers, body: "{" });
    assert.equal(malformed.status, 422);
  });
});
