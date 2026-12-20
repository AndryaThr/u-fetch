import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();

describe("routes cookies (plan 19)", () => {
  it("/cookies/set pose un cookie et redirige vers /cookies", async () => {
    const response = await t.fetch("/cookies/set?session=abc", { redirect: "manual" });
    assert.equal(response.status, 302);
    assert.equal(response.headers.get("location"), "/cookies");
    assert.match(response.headers.get("set-cookie"), /^session=abc; Path=\//);
    const read = await t.json("/cookies", { headers: { cookie: "session=abc" } });
    assert.equal(read.body.cookies.session, "abc");
  });

  it("/cookies/delete expire le cookie", async () => {
    const response = await t.fetch("/cookies/delete?name=session", { redirect: "manual" });
    assert.equal(response.status, 302);
    assert.match(response.headers.get("set-cookie"), /^session=; Path=\/; Max-Age=0/);
  });
});
