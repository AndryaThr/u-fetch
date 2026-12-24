import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();

/** Valeur d'exemple d'un paramètre ou d'un schéma (exemples posés à la main). */
const example = (schema = {}) => schema.example ?? (schema.type === "integer" ? 0 : "string");

describe("backend OpenAPI (plan 22)", () => {
  it("décrit le serveur courant et des routes qui existent", async () => {
    const { status, body } = await t.json("/openapi.json");
    assert.equal(status, 200);
    assert.equal(body.openapi, "3.1.0");
    assert.equal(body.servers[0].url, t.url);
    for (const [path, item] of Object.entries(body.paths)) {
      for (const [method, op] of Object.entries(item)) {
        let url = path;
        const query = new URLSearchParams();
        const headers = {};
        for (const p of op.parameters ?? []) {
          const value = String(example(p.schema));
          if (p.in === "path") url = url.replace(`{${p.name}}`, encodeURIComponent(value));
          if (p.in === "query") query.set(p.name, value);
          if (p.in === "header") headers[p.name] = value;
        }
        let body;
        const content = op.requestBody?.content ?? {};
        if (content["application/json"]) {
          headers["content-type"] = "application/json";
          body = JSON.stringify(content["application/json"].example ?? {});
        }
        const qs = query.size ? `?${query}` : "";
        const res = await t.fetch(url + qs, { method: method.toUpperCase(), headers, body });
        assert.ok(res.status < 300, `${method} ${path} → ${res.status}`);
        await res.arrayBuffer();
      }
    }
  });

  it("se retouche par l'admin et revient avec reset", async () => {
    const patch = (body) =>
      t.fetch("/__admin/openapi", { method: "PATCH", body: JSON.stringify(body) });
    const spec = async () => (await t.json("/openapi.json")).body.paths;
    const operation = { operationId: "extra", responses: { 200: { description: "OK" } } };
    const res = await patch({ set: { "/extra": { get: operation } }, remove: ["DELETE /delete"] });
    assert.equal(res.status, 200);
    let paths = await spec();
    assert.deepEqual(paths["/extra"].get, operation);
    assert.equal(paths["/delete"], undefined);
    assert.equal((await patch({ set: { extra: {} } })).status, 400);
    assert.equal((await patch({ other: 1 })).status, 400);
    await t.fetch("/__admin/reset", { method: "POST" });
    paths = await spec();
    assert.equal(paths["/extra"], undefined);
    assert.ok(paths["/delete"].delete);
  });
});
