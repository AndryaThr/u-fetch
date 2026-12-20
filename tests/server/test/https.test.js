import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import http2 from "node:http2";
import { after, before, describe, it } from "node:test";
import { createTestServer } from "../src/server.js";

const ca = readFileSync(new URL("../certs/ca.crt", import.meta.url));

describe("HTTPS (HTTP/2 + HTTP/1.1)", () => {
  const ctx = {};
  before(async () => {
    ctx.server = createTestServer();
    await ctx.server.listen(0);
    ctx.url = await ctx.server.listenTls(0);
  });
  after(() => ctx.server.close());

  it("sert les mêmes routes en HTTP/2, certifiées par la CA de test", async () => {
    const client = http2.connect(ctx.url, { ca, servername: "localhost" });
    try {
      const req = client.request({ ":path": "/anything/h2?x=1" });
      let body = "";
      req.setEncoding("utf8");
      req.on("data", (c) => (body += c));
      const [headers] = await new Promise((resolve) => req.on("response", (h) => resolve([h])));
      await new Promise((resolve) => req.on("end", resolve));
      assert.equal(headers[":status"], 200);
      assert.equal(JSON.parse(body).path, "/anything/h2");
    } finally {
      client.close();
    }
  });
});
