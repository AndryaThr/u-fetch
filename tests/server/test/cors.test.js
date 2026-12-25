import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const closed = useServer();
const open = useServer({ cors: true });
const ORIGIN = "http://localhost:5173";
const ask = (t, origin, init = {}) =>
  t.fetch("/health", { ...init, headers: { origin, ...init.headers } });

describe("CORS", () => {
  it("reste fermé par défaut", async () => {
    const res = await ask(closed, ORIGIN);
    assert.equal(res.headers.get("access-control-allow-origin"), null);
  });

  it("s'ouvre aux pages de cette machine seulement", async () => {
    const res = await ask(open, ORIGIN);
    assert.equal(res.headers.get("access-control-allow-origin"), ORIGIN);
    const other = await ask(open, "https://example.com");
    assert.equal(other.headers.get("access-control-allow-origin"), null);
  });

  it("répond au contrôle préalable, en-têtes demandés compris", async () => {
    const res = await ask(open, ORIGIN, {
      method: "OPTIONS",
      headers: {
        "access-control-request-method": "PATCH",
        "access-control-request-headers": "authorization,x-test",
      },
    });
    assert.equal(res.status, 204);
    assert.equal(res.headers.get("access-control-allow-headers"), "authorization,x-test");
    assert.match(res.headers.get("access-control-allow-methods"), /PATCH/);
  });
});
