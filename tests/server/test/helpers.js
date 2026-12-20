import { after, before, beforeEach } from "node:test";
import { createTestServer } from "../src/server.js";

/** Démarre un serveur par fichier de test, réinitialisé avant chaque test. */
export function useServer(config) {
  const ctx = {};
  before(async () => {
    ctx.server = createTestServer({ config });
    ctx.url = await ctx.server.listen(0);
  });
  beforeEach(() => ctx.server.state.reset());
  after(() => ctx.server.close());
  ctx.fetch = (path, init) => fetch(ctx.url + path, init);
  ctx.json = async (path, init) => {
    const res = await ctx.fetch(path, init);
    return { status: res.status, headers: res.headers, body: await res.json() };
  };
  ctx.admin = (path, method = "GET", body) =>
    ctx.json(`/__admin${path}`, {
      method,
      headers: { "content-type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  return ctx;
}
