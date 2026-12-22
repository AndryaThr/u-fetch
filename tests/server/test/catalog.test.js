import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();

async function bearer() {
  const { body } = await t.json("/auth/login", {
    method: "POST",
    body: JSON.stringify({ username: "demo", password: "demo" }),
  });
  return { authorization: `Bearer ${body.token}` };
}

const job = (options) => t.json("/jobs", { method: "POST", body: JSON.stringify(options) });

describe("catalogue (plan 32)", () => {
  it("partage le catalogue entre les 8 catégories", async () => {
    const headers = await bearer();
    const { body: categories } = await t.json("/categories");
    assert.equal(categories.length, 8);
    let total = 0;
    const seen = new Set();
    for (const { name } of categories) {
      const url = `/products?category=${name}&size=100`;
      const first = (await t.json(url, { headers })).body;
      total += first.total;
      for (let page = 1; page <= first.totalPages; page++) {
        const { body } = await t.json(`${url}&page=${page}`, { headers });
        for (const item of body.items) {
          assert.equal(item.category, name);
          seen.add(item.id);
        }
      }
      const after = await t.json(`${url}&page=${first.totalPages + 1}`, { headers });
      assert.deepEqual(after.body.items, []);
    }
    assert.equal(total, 1234);
    assert.equal(seen.size, 1234);
    assert.equal((await t.fetch("/products?category=Nope", { headers })).status, 400);
    assert.equal((await t.fetch("/products?category=Books")).status, 401);
  });
});

describe("tâches longues (plan 32)", () => {
  it("passe par pending et running avant done ou failed", async () => {
    for (const [fail, end] of [
      [false, "done"],
      [true, "failed"],
    ]) {
      const created = await job({ durationMs: 240, fail });
      assert.equal(created.status, 202);
      const location = created.headers.get("location");
      assert.equal(location, `/jobs/${created.body.id}`);
      const states = [];
      while (states.at(-1) !== end && states.length < 200) {
        const { body } = await t.json(location);
        if (states.at(-1) !== body.state) states.push(body.state);
        await new Promise((resolve) => setTimeout(resolve, 10));
      }
      assert.deepEqual(states, ["pending", "running", end]);
    }
  });

  it("refuse une durée invalide et une tâche inconnue", async () => {
    assert.equal((await job({ durationMs: -1 })).status, 400);
    assert.equal((await t.fetch("/jobs/99")).status, 404);
  });
});
