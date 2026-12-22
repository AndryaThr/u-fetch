import { badRequest, intParam, sendJson } from "../http.js";
import { CATEGORIES, product, unauthorized, userOf } from "./auth.js";

const MAX_JOB_MS = 60_000;

/** Identifiants d'une page du catalogue, tous produits ou d'une catégorie. */
function pageIds(total, category, page, size) {
  const step = category === null ? 1 : CATEGORIES.length;
  const first = category === null ? 1 : CATEGORIES.indexOf(category) + 1;
  // Les catégories se suivent dans l'ordre des identifiants.
  const count = first > total ? 0 : Math.floor((total - first) / step) + 1;
  const ids = [];
  for (let i = (page - 1) * size; i < Math.min(page * size, count); i++) {
    ids.push(first + i * step);
  }
  return { ids, count };
}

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
      const size = q.has("size") ? intParam("size", q.get("size"), 1, 100) : 10;
      const category = q.get("category");
      if (category !== null && !CATEGORIES.includes(category)) {
        throw badRequest(`catégorie inconnue : ${category}`);
      }
      const { ids, count } = pageIds(ctx.state.config.productCount, category, page, size);
      sendJson(ctx.res, 200, {
        page,
        size,
        total: count,
        totalPages: Math.ceil(count / size),
        items: ids.map(product),
      });
    })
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
