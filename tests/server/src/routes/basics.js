import { describeBody } from "../body.js";
import { describeContent } from "../content.js";
import { intParam, prng, sendJson, sleep, write } from "../http.js";

export const MAX_BYTES = 100 * 1024 * 1024;
export const MAX_JSON_ITEMS = 10_000_000;
const CHUNK = 64 * 1024;

function parseCookies(header = "") {
  const cookies = {};
  for (const part of header.split(";")) {
    const i = part.indexOf("=");
    if (i > 0) cookies[part.slice(0, i).trim()] = part.slice(i + 1).trim();
  }
  return cookies;
}

/**
 * Ce que le serveur a reçu : méthode, URL, query, headers, cookies, body, et `content`,
 * le body résumé selon son type (voir `describeContent`).
 */
export function echo(ctx) {
  const query = {};
  for (const key of new Set(ctx.url.searchParams.keys())) {
    const values = ctx.url.searchParams.getAll(key);
    query[key] = values.length === 1 ? values[0] : values;
  }
  return {
    method: ctx.req.method,
    url: ctx.req.url,
    path: ctx.url.pathname,
    query,
    headers: ctx.req.headers,
    cookies: parseCookies(ctx.req.headers.cookie),
    ...describeBody(ctx.body),
    content: describeContent(ctx.req.headers["content-type"], ctx.body),
  };
}

/** Objet JSON déterministe pour l'élément `i`. */
function jsonItem(i) {
  const r = prng(i + 1);
  return {
    id: i + 1,
    name: `Item ${i + 1}`,
    value: Math.round(r() * 1e6) / 100,
    active: r() < 0.5,
    tags: ["alpha", "beta", "gamma", "delta"].filter(() => r() < 0.5),
  };
}

export function basicRoutes(router) {
  router
    .add("GET", "/health", "Santé du serveur", (ctx) => sendJson(ctx.res, 200, { status: "ok" }))
    .add("GET", "/load/ok", "Petite réponse fixe, pour les tests de charge", (ctx) =>
      ctx.res
        .writeHead(200, { "content-type": "application/json", "content-length": "11" })
        .end('{"ok":true}'),
    )
    .add("ANY", "/anything", "Echo de la requête", (ctx) => sendJson(ctx.res, 200, echo(ctx)))
    .add("ANY", "/anything/*", "Echo de la requête (tout sous-chemin)", (ctx) =>
      sendJson(ctx.res, 200, echo(ctx)),
    )
    .add("ANY", "/status/:code", "Répond avec le statut demandé (200 à 599)", (ctx) => {
      const status = intParam("code", ctx.params.code, 200, 599);
      if (status === 204 || status === 304) {
        ctx.res.writeHead(status).end();
      } else {
        sendJson(ctx.res, status, { status });
      }
    })
    .add(
      "ANY",
      "/delay/:ms",
      "Attend :ms millisecondes (≤ 60 000) puis renvoie l'echo",
      async (ctx) => {
        const ms = intParam("ms", ctx.params.ms, 0, 60_000);
        await sleep(ms, ctx.signal);
        if (!ctx.signal.aborted) sendJson(ctx.res, 200, { delayMs: ms, ...echo(ctx) });
      },
    )
    .add("GET", "/bytes/:n", "n octets déterministes (≤ 100 Mo), ?seed=", async (ctx) => {
      const n = intParam("n", ctx.params.n, 0, MAX_BYTES);
      const q = ctx.url.searchParams;
      const seed = q.has("seed") ? intParam("seed", q.get("seed"), 0, 2 ** 32 - 1) : 0;
      const random = prng(seed);
      ctx.res.writeHead(200, { "content-type": "application/octet-stream", "content-length": n });
      for (let sent = 0; sent < n; sent += CHUNK) {
        const chunk = Buffer.allocUnsafe(Math.min(CHUNK, n - sent));
        for (let i = 0; i < chunk.length; i += 4) {
          const word = (random() * 4294967296) >>> 0;
          for (let b = 0; b < 4 && i + b < chunk.length; b++)
            chunk[i + b] = (word >>> (8 * b)) & 0xff;
        }
        if (!(await write(ctx.res, chunk))) return;
      }
      ctx.res.end();
    })
    .add(
      "GET",
      "/json/large",
      "Tableau JSON en flux, ?items= (≤ 10 000 000, défaut 1 000)",
      async (ctx) => {
        const q = ctx.url.searchParams;
        const items = q.has("items") ? intParam("items", q.get("items"), 0, MAX_JSON_ITEMS) : 1000;
        ctx.res.writeHead(200, { "content-type": "application/json; charset=utf-8" });
        let buffer = "[";
        for (let i = 0; i < items; i++) {
          buffer += (i ? ",\n" : "\n") + JSON.stringify(jsonItem(i));
          if (buffer.length >= CHUNK) {
            if (!(await write(ctx.res, buffer))) return;
            buffer = "";
          }
        }
        ctx.res.end(buffer + (items ? "\n]\n" : "]\n"));
      },
    )
    .add(
      "GET",
      "/volatile",
      "Réponse avec identifiant et horodatage changeants (snapshots)",
      (ctx) =>
        sendJson(ctx.res, 200, {
          id: `volatile-${ctx.state.seq}`,
          timestamp: Date.now(),
          nested: { id: ctx.state.seq + 1, name: "stable" },
          name: "Snapshot stable",
        }),
    );
}
