import { badRequest, intParam, sendJson } from "../http.js";
import { CATEGORIES, product, unauthorized, userOf } from "./auth.js";

const MAX_JOB_MS = 60_000;
const MAX_SIZE = 1000;

/** Identifiants à partir du rang `offset`, tous produits ou d'une catégorie. */
function sliceIds(total, category, offset, size) {
  const step = category === null ? 1 : CATEGORIES.length;
  const first = category === null ? 1 : CATEGORIES.indexOf(category) + 1;
  // Les catégories se suivent dans l'ordre des identifiants.
  const count = first > total ? 0 : Math.floor((total - first) / step) + 1;
  const ids = [];
  for (let i = offset; i < Math.min(offset + size, count); i++) {
    ids.push(first + i * step);
  }
  return { ids, count };
}

/** Produits à partir d'un rang, pour les paginations sans catégorie. */
function sliceOf(ctx, offset, size) {
  const { ids, count } = sliceIds(ctx.state.config.productCount, null, offset, size);
  const next = offset + size;
  return { items: ids.map(product), total: count, next: next < count ? next : null };
}

const sizeOf = (q, name) => (q.has(name) ? intParam(name, q.get(name), 1, MAX_SIZE) : 10);

const offsetOf = (q, name) => (q.has(name) ? intParam(name, q.get(name), 0, 2_000_000) : 0);

/** Curseur opaque : seul le serveur sait le lire. */
const encodeCursor = (offset) => Buffer.from(`o:${offset}`).toString("base64url");

function decodeCursor(cursor) {
  const text = Buffer.from(cursor, "base64url").toString("utf8");
  if (!/^o:\d{1,7}$/.test(text)) throw badRequest("curseur invalide");
  return Number(text.slice(2));
}

/** Route paginée protégée comme `/products`. */
const guarded = (send) => (ctx) =>
  userOf(ctx) ? send(ctx, ctx.url.searchParams) : unauthorized(ctx, 'Bearer realm="u-fetch"');

function jobOptions(ctx) {
  let body;
  try {
    body = JSON.parse(ctx.body.toString("utf8") || "{}");
  } catch {
    throw badRequest("body JSON invalide");
  }
  return {
    durationMs: intParam("durationMs", body?.durationMs ?? 300, 0, MAX_JOB_MS),
    fail: body?.fail === true,
  };
}

/** Un tiers du temps en attente, puis en cours jusqu'à la fin. */
function jobState(job) {
  const elapsed = performance.now() - job.startedAt;
  if (elapsed >= job.durationMs) return job.fail ? "failed" : "done";
  return elapsed * 3 < job.durationMs ? "pending" : "running";
}

/** Catalogue et tâches longues : boucles des automatisations (plan 32). */
export function catalogRoutes(router) {
  router
    .add("GET", "/categories", "Les 8 catégories du catalogue", (ctx) => {
      sendJson(
        ctx.res,
        200,
        CATEGORIES.map((name, index) => ({ id: index + 1, name })),
      );
    })
    .add("GET", "/products", "Catalogue paginé protégé (?page=&size=&category=)", (ctx) => {
      if (!userOf(ctx)) return unauthorized(ctx, 'Bearer realm="u-fetch"');
      const q = ctx.url.searchParams;
      const page = q.has("page") ? intParam("page", q.get("page"), 1, 1_000_000) : 1;
      const size = q.has("size") ? intParam("size", q.get("size"), 1, MAX_SIZE) : 10;
      const category = q.get("category");
      if (category !== null && !CATEGORIES.includes(category)) {
        throw badRequest(`catégorie inconnue : ${category}`);
      }
      const { ids, count } = sliceIds(
        ctx.state.config.productCount,
        category,
        (page - 1) * size,
        size,
      );
      sendJson(ctx.res, 200, {
        page,
        size,
        total: count,
        totalPages: Math.ceil(count / size),
        items: ids.map(product),
      });
    })
    .add(
      "GET",
      "/products/offset",
      "Catalogue par décalage (?offset=&limit=)",
      guarded((ctx, q) => {
        const { items, total } = sliceOf(ctx, offsetOf(q, "offset"), sizeOf(q, "limit"));
        sendJson(ctx.res, 200, { total, items });
      }),
    )
    .add(
      "GET",
      "/products/cursor",
      "Catalogue par curseur (?cursor=&limit=) : meta.next_cursor",
      guarded((ctx, q) => {
        const offset = q.has("cursor") ? decodeCursor(q.get("cursor")) : 0;
        const { items, next } = sliceOf(ctx, offset, sizeOf(q, "limit"));
        const cursor = next === null ? null : encodeCursor(next);
        sendJson(ctx.res, 200, { items, meta: { next_cursor: cursor } });
      }),
    )
    .add(
      "GET",
      "/products/link",
      "Catalogue par header Link (?offset=&limit=, RFC 8288)",
      guarded((ctx, q) => {
        const size = sizeOf(q, "limit");
        const { items, next } = sliceOf(ctx, offsetOf(q, "offset"), size);
        const url = (offset) => `</products/link?offset=${offset}&limit=${size}>`;
        const links = [`${url(0)}; rel="first"`];
        if (next !== null) links.push(`${url(next)}; rel="next"`);
        sendJson(ctx.res, 200, items, { link: links.join(", ") });
      }),
    )
    .add(
      "GET",
      "/products/next",
      "Catalogue par URL complète (?offset=&limit=) : links.next",
      guarded((ctx, q) => {
        const size = sizeOf(q, "limit");
        const { items, next } = sliceOf(ctx, offsetOf(q, "offset"), size);
        const url = new URL(
          `/products/next?offset=${next}&limit=${size}`,
          `http://${ctx.req.headers.host}`,
        );
        sendJson(ctx.res, 200, { items, links: { next: next === null ? null : url.href } });
      }),
    )
    .add("POST", "/jobs", "Tâche longue ({durationMs, fail}) → 202 + Location", (ctx) => {
      const id = String(ctx.state.jobs.size + 1);
      ctx.state.jobs.set(id, { ...jobOptions(ctx), startedAt: performance.now() });
      sendJson(ctx.res, 202, { id, state: "pending" }, { location: `/jobs/${id}` });
    })
    .add("GET", "/jobs/:id", "État : pending → running → done | failed", (ctx) => {
      const job = ctx.state.jobs.get(ctx.params.id);
      if (!job) return sendJson(ctx.res, 404, { code: "job-not-found", id: ctx.params.id });
      sendJson(ctx.res, 200, { id: ctx.params.id, state: jobState(job) });
    });
}
