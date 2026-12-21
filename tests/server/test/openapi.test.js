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
});
