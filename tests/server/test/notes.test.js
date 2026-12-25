import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();
const send = (path, method, body) =>
  t.json(path, {
    method,
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });

describe("/notes", () => {
  it("crée, lit, modifie, remplace et supprime sans authentification", async () => {
    const created = await send("/notes", "POST", { title: "Essai", tags: ["a"] });
    assert.equal(created.status, 201);
    assert.equal(created.headers.get("location"), "/notes/4");
    assert.deepEqual(created.body, { id: 4, tags: ["a"], done: false, title: "Essai" });
    assert.equal((await send("/notes/4", "PATCH", { done: true })).body.tags[0], "a");
    assert.deepEqual((await send("/notes/4", "PUT", { title: "Neuf" })).body.tags, []);
    assert.equal((await t.fetch("/notes/4", { method: "DELETE" })).status, 204);
    assert.equal((await t.json("/notes/4")).status, 404);
  });

  it("filtre la liste", async () => {
    assert.equal((await t.json("/notes")).body.total, 3);
    assert.equal((await t.json("/notes?tag=aide")).body.total, 2);
    assert.equal((await t.json("/notes?q=TEST&done=false")).body.total, 1);
  });

  it("refuse une note invalide", async () => {
    for (const body of [{}, { title: "" }, { title: "a", autre: 1 }, { title: "a", tags: "b" }, []])
      assert.equal((await send("/notes", "POST", body)).status, 400);
    assert.equal((await send("/notes/1", "PATCH", { done: "oui" })).status, 400);
  });
});
