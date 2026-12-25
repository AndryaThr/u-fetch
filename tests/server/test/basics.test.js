import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();

describe("index et santé", () => {
  it("GET / liste les routes avec leur description", async () => {
    const { status, body } = await t.json("/");
    assert.equal(status, 200);
    const paths = body.routes.map((r) => `${r.method} ${r.path}`);
    for (const p of ["GET /health", "ANY /anything/*", "ANY /status/:code", "GET /bytes/:n"]) {
      assert.ok(paths.includes(p), p);
    }
    assert.ok(body.routes.every((r) => r.description.length > 0));
  });

  it("GET /health", async () => {
    assert.deepEqual((await t.json("/health")).body, { status: "ok" });
  });

  it("GET /load/ok", async () => {
    const { status, headers, body } = await t.json("/load/ok");
    assert.equal(status, 200);
    assert.equal(headers.get("content-length"), "11");
    assert.deepEqual(body, { ok: true });
  });

  it("route inconnue : 404, méthode refusée : 405", async () => {
    assert.equal((await t.json("/nope")).status, 404);
    assert.equal((await t.json("/health", { method: "DELETE" })).status, 405);
  });
});

describe("/anything", () => {
  it("renvoie méthode, query, headers, cookies et body texte", async () => {
    const { body } = await t.json("/anything/a/b?x=1&x=2&y=3", {
      method: "PUT",
      headers: { cookie: "session=abc; theme=dark", "x-test": "oui" },
      body: "bonjour",
    });
    assert.equal(body.method, "PUT");
    assert.equal(body.path, "/anything/a/b");
    assert.deepEqual(body.query, { x: ["1", "2"], y: "3" });
    assert.deepEqual(body.cookies, { session: "abc", theme: "dark" });
    assert.equal(body.headers["x-test"], "oui");
    assert.equal(body.body, "bonjour");
    assert.equal(body.bodyEncoding, "utf8");
  });

  it("encode en base64 un body binaire", async () => {
    const bytes = Buffer.from([0xff, 0x00, 0xfe]);
    const { body } = await t.json("/anything", { method: "POST", body: bytes });
    assert.equal(body.bodyEncoding, "base64");
    assert.equal(body.body, bytes.toString("base64"));
  });
});

describe("/status et /delay", () => {
  it("répond avec le statut demandé", async () => {
    assert.equal((await t.json("/status/418")).status, 418);
    assert.equal((await t.fetch("/status/204")).status, 204);
  });

  it("refuse un statut invalide avec un 400", async () => {
    for (const code of ["99", "600", "abc"]) {
      const { status, body } = await t.json(`/status/${code}`);
      assert.equal(status, 400);
      assert.equal(body.error.code, "bad-request");
    }
  });

  it("attend le délai demandé", async () => {
    const start = performance.now();
    const { body } = await t.json("/delay/120");
    assert.ok(performance.now() - start >= 110);
    assert.equal(body.delayMs, 120);
    assert.equal((await t.json("/delay/60001")).status, 400);
  });

  it("journalise une requête interrompue par le client", async () => {
    await assert.rejects(t.fetch("/delay/2000", { signal: AbortSignal.timeout(100) }));
    await new Promise((r) => setTimeout(r, 50));
    const { body } = await t.admin("/log?path=/delay/2000");
    assert.equal(body.entries[0].aborted, true);
  });
});

describe("/bytes et /json/large", () => {
  const sha = (buf) => createHash("sha256").update(buf).digest("hex");

  it("renvoie n octets déterministes selon la graine", async () => {
    const a = Buffer.from(await (await t.fetch("/bytes/100000?seed=7")).arrayBuffer());
    const b = Buffer.from(await (await t.fetch("/bytes/100000?seed=7")).arrayBuffer());
    const c = Buffer.from(await (await t.fetch("/bytes/100000?seed=8")).arrayBuffer());
    assert.equal(a.length, 100000);
    assert.equal(sha(a), sha(b));
    assert.notEqual(sha(a), sha(c));
  });

  it("limite /bytes à 100 Mo", async () => {
    assert.equal((await t.json(`/bytes/${100 * 1024 * 1024 + 1}`)).status, 400);
  });

  it("produit un tableau JSON valide et déterministe", async () => {
    const { body } = await t.json("/json/large?items=5000");
    assert.equal(body.length, 5000);
    assert.equal(body[4999].id, 5000);
    const again = await t.json("/json/large?items=5000");
    assert.deepEqual(again.body[123], body[123]);
    assert.deepEqual((await t.json("/json/large?items=0")).body, []);
    assert.equal((await t.json("/json/large?items=-1")).status, 400);
  });
});
