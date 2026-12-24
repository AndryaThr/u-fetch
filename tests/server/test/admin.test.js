import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();

describe("/__admin/config", () => {
  it("lit et modifie la configuration", async () => {
    const { body } = await t.admin("/config");
    assert.equal(body.productCount, 1234);
    const patched = await t.admin("/config", "PATCH", { productCount: 10, failRate: 0.5 });
    assert.equal(patched.status, 200);
    assert.equal(patched.body.productCount, 10);
    assert.equal(patched.body.failRate, 0.5);
  });

  it("refuse une clé inconnue ou une valeur invalide", async () => {
    for (const patch of [
      { nope: 1 },
      { failRate: 2 },
      { rateLimit: { requests: 0, windowMs: 1 } },
    ]) {
      const { status, body } = await t.admin("/config", "PATCH", patch);
      assert.equal(status, 400);
      assert.equal(body.error.code, "bad-request");
    }
    const bad = await t.json("/__admin/config", { method: "PATCH", body: "{" });
    assert.equal(bad.status, 400);
  });

  it("applique la latence et le taux d'échec, sans toucher l'admin", async () => {
    await t.admin("/config", "PATCH", { latencyMs: 100, failRate: 1 });
    const start = performance.now();
    assert.equal((await t.json("/health")).status, 503);
    assert.ok(performance.now() - start >= 90);
    assert.equal((await t.admin("/config")).status, 200);
  });

  it("applique la limite de débit avec Retry-After", async () => {
    await t.admin("/config", "PATCH", { rateLimit: { requests: 2, windowMs: 60000 } });
    assert.equal((await t.fetch("/health")).status, 200);
    assert.equal((await t.fetch("/health")).status, 200);
    const limited = await t.fetch("/health");
    assert.equal(limited.status, 429);
    assert.equal(limited.headers.get("retry-after"), "60");
  });
});

describe("/__admin/reset", () => {
  it("remet la configuration et vide journal et pannes", async () => {
    await t.admin("/config", "PATCH", { latencyMs: 5 });
    await t.admin("/faults", "POST", { path: "/health", status: 500 });
    await t.fetch("/anything");
    await t.admin("/reset", "POST");
    assert.equal((await t.admin("/config")).body.latencyMs, 0);
    assert.deepEqual((await t.admin("/faults")).body.faults, []);
    assert.deepEqual((await t.admin("/log")).body.entries, []);
  });
});

describe("/__admin/log", () => {
  it("journalise les requêtes hors admin, filtrées par chemin, since et limit", async () => {
    await t.fetch("/anything/a?x=1", { method: "POST", body: "corps" });
    await t.fetch("/status/404");
    await t.fetch("/anything/b");
    const all = (await t.admin("/log")).body.entries;
    assert.equal(all.length, 3);
    const [first] = all;
    assert.equal(first.seq, 1);
    assert.equal(first.method, "POST");
    assert.equal(first.path, "/anything/a");
    assert.deepEqual(first.query, { x: "1" });
    assert.equal(first.body, "corps");
    assert.equal(first.status, 200);
    assert.equal(first.aborted, false);
    assert.ok(first.receivedAt > 1e12 && first.durationMs >= 0);
    assert.equal(all[1].status, 404);

    assert.equal((await t.admin("/log?path=/anything/*")).body.entries.length, 2);
    assert.deepEqual(
      (await t.admin("/log?since=1&limit=1")).body.entries.map((e) => e.seq),
      [3],
    );
    assert.equal((await t.admin("/log?limit=0")).status, 400);
  });

  it("tronque les bodies journalisés à 64 Ko", async () => {
    await t.fetch("/anything", { method: "POST", body: "x".repeat(70 * 1024) });
    const [entry] = (await t.admin("/log")).body.entries;
    assert.equal(entry.body.length, 64 * 1024);
    assert.equal(entry.bodyTruncated, true);
  });

  it("DELETE vide le journal", async () => {
    await t.fetch("/health");
    await t.admin("/log", "DELETE");
    assert.deepEqual((await t.admin("/log")).body.entries, []);
  });
});

describe("/__admin/inflight-max", () => {
  it("compte les requêtes en cours et remet le maximum à zéro", async () => {
    const before = (await t.admin("/inflight-max")).body;
    assert.equal(before.inflight, 0);
    assert.equal(before.max, 0);
    const runs = [1, 2, 3].map((n) => t.fetch(`/delay/120?n=${n}`));
    await Promise.all(runs);
    await new Promise((resolve) => setTimeout(resolve, 30));
    const peak = (await t.admin("/inflight-max")).body;
    assert.ok(peak.max >= 3, JSON.stringify(peak));
    assert.equal(peak.inflight, 0);
    const again = (await t.admin("/inflight-max")).body;
    assert.equal(again.max, 0);
  });
});

describe("limites", () => {
  it("refuse un body de plus de 50 Mo avec un 413", async () => {
    const res = await t.fetch("/anything", {
      method: "POST",
      body: Buffer.alloc(50 * 1024 * 1024 + 1),
    });
    assert.equal(res.status, 413);
  });
});
