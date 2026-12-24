import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();

describe("page qui appelle l'API (plan 61)", () => {
  it("contient un script autonome et bien fermé", async () => {
    const res = await t.fetch("/pages/calls");
    assert.match(res.headers.get("content-type"), /text\/html/);
    const html = await res.text();
    const script = html.match(/<script>([\s\S]*?)<\/script>/)[1];
    assert.doesNotThrow(() => new Function(script));
    for (const path of ["/anything/xhr", "/gzip", "/graphql", "/soap", "/ws/echo", "/sse?"])
      assert.ok(script.includes(path), path);
  });
});
