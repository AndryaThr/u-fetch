import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();

describe("/__admin/faults", () => {
  it("cible un chemin et une query, une seule fois", async () => {
    const created = await t.admin("/faults", "POST", {
      path: "/anything/products",
      query: { page: "37" },
      status: 401,
      times: 1,
    });
    assert.equal(created.status, 201);
    assert.equal((await t.fetch("/anything/products?page=36")).status, 200);
    assert.equal((await t.fetch("/anything/products?page=37")).status, 401);
    assert.equal((await t.fetch("/anything/products?page=37")).status, 200);
    assert.deepEqual((await t.admin("/faults")).body.faults, []);
  });

  it("gère préfixe, méthode, skip, body et headers", async () => {
    await t.admin("/faults", "POST", {
      path: "/anything/*",
      method: "post",
      skip: 1,
      status: 418,
      body: { teapot: true },
      headers: { "x-fault": "1" },
    });
    assert.equal((await t.fetch("/anything/x", { method: "POST" })).status, 200);
    const hit = await t.json("/anything/y", { method: "POST" });
    assert.equal(hit.status, 418);
    assert.deepEqual(hit.body, { teapot: true });
    assert.equal(hit.headers.get("x-fault"), "1");
    assert.equal((await t.fetch("/anything/y")).status, 200);
  });

  it("coupe la connexion (drop) après un délai", async () => {
    await t.admin("/faults", "POST", { path: "/health", drop: true, delayMs: 50 });
    await assert.rejects(t.fetch("/health"));
  });

  it("refuse une panne invalide et retire une panne par id", async () => {
    for (const fault of [
      {},
      { path: "x", status: 500 },
      { path: "/a" },
      { path: "/a", status: 500, bad: 1 },
    ]) {
      assert.equal((await t.admin("/faults", "POST", fault)).status, 400);
    }
    const { body } = await t.admin("/faults", "POST", { path: "/health", status: 500 });
    assert.equal((await t.admin(`/faults/${body.id}`, "DELETE")).status, 200);
    assert.equal((await t.admin(`/faults/${body.id}`, "DELETE")).status, 404);
    await t.admin("/faults", "POST", { path: "/health", status: 500 });
    await t.admin("/faults", "DELETE");
    assert.equal((await t.fetch("/health")).status, 200);
  });
});
