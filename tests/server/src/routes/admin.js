import { badRequest, HttpError, intParam, sendJson } from "../http.js";
import { MAX_LOG_ENTRIES } from "../state.js";
import { parseFault } from "./faults.js";

function json(ctx) {
  const raw = ctx.body.toString("utf8");
  try {
    return JSON.parse(raw);
  } catch {
    throw badRequest("body JSON invalide");
  }
}

/** API d'administration : jamais soumise aux pannes, à la latence ni à la limite de débit. */
export function adminRoutes(router, state) {
  router
    .add("GET", "/__admin/config", "Configuration courante", (ctx) =>
      sendJson(ctx.res, 200, state.config),
    )
    .add(
      "PATCH",
      "/__admin/config",
      "Modifie la configuration (tokenTtlMs, productCount, latencyMs, failRate, rateLimit)",
      (ctx) => {
        state.patchConfig(json(ctx));
        sendJson(ctx.res, 200, state.config);
      },
    )
    .add(
      "POST",
      "/__admin/reset",
      "Configuration initiale, données régénérées, jetons, journal et pannes vidés",
      (ctx) => {
        state.reset();
        sendJson(ctx.res, 200, { reset: true });
      },
    )
    .add(
      "GET",
      "/__admin/inflight-max",
      "Requêtes hors admin en cours et maximum observé ; le maximum est remis à zéro",
      (ctx) => {
        const max = state.inflightMax;
        state.inflightMax = state.inflight;
        sendJson(ctx.res, 200, { inflight: state.inflight, max });
      },
    )
    .add("GET", "/__admin/log", "Journal des requêtes (?path=&since=&limit=)", (ctx) => {
      const q = ctx.url.searchParams;
      const since = q.has("since")
        ? intParam("since", q.get("since"), 0, Number.MAX_SAFE_INTEGER)
        : 0;
      const limit = q.has("limit")
        ? intParam("limit", q.get("limit"), 1, MAX_LOG_ENTRIES)
        : MAX_LOG_ENTRIES;
      const path = q.get("path");
      const matches = (p) =>
        !path || (path.endsWith("*") ? p.startsWith(path.slice(0, -1)) : p === path);
      const entries = state.log.filter((e) => e.seq > since && matches(e.path)).slice(-limit);
      sendJson(ctx.res, 200, { entries });
    })
    .add("DELETE", "/__admin/log", "Vide le journal", (ctx) => {
      state.log = [];
      sendJson(ctx.res, 200, { cleared: true });
    })
    .add("GET", "/__admin/faults", "Pannes injectées", (ctx) =>
      sendJson(ctx.res, 200, { faults: state.faults }),
    )
    .add(
      "POST",
      "/__admin/faults",
      "Ajoute une panne (path, method, query, status, body, headers, delayMs, drop, skip, times)",
      (ctx) => {
        const fault = { id: ++state.faultSeq, ...parseFault(json(ctx)), matched: 0, applied: 0 };
        state.faults.push(fault);
        sendJson(ctx.res, 201, fault);
      },
    )
    .add("DELETE", "/__admin/faults", "Retire toutes les pannes", (ctx) => {
      state.faults = [];
      sendJson(ctx.res, 200, { cleared: true });
    })
    .add("DELETE", "/__admin/faults/:id", "Retire une panne", (ctx) => {
      const id = intParam("id", ctx.params.id, 1, Number.MAX_SAFE_INTEGER);
      const before = state.faults.length;
      state.faults = state.faults.filter((f) => f.id !== id);
      if (state.faults.length === before)
        throw new HttpError(404, "not-found", `panne ${id} inconnue`);
      sendJson(ctx.res, 200, { removed: id });
    })
    .add(
      "PATCH",
      "/__admin/openapi",
      "Retouche /openapi.json : { set: { chemin: { méthode: opération } }, remove: ['GET /chemin'] }",
      (ctx) => {
        const { set = {}, remove = [], ...rest } = json(ctx);
        if (Object.keys(rest).length > 0 || !Array.isArray(remove)) {
          throw badRequest("attendu : { set, remove }");
        }
        for (const [path, item] of Object.entries(set)) {
          if (!path.startsWith("/")) throw badRequest(`chemin invalide : ${path}`);
          for (const [method, operation] of Object.entries(item)) {
            state.openapi.set(`${method.toLowerCase()} ${path}`, operation);
          }
        }
        for (const route of remove) {
          const [method, path] = String(route).split(" ");
          if (!path) throw badRequest(`opération invalide : ${route}`);
          state.openapi.set(`${method.toLowerCase()} ${path}`, null);
        }
        sendJson(ctx.res, 200, { edits: state.openapi.size });
      },
    )
    .add("GET", "/__admin/proxy-log", "Hôtes traversés par le proxy CONNECT", (ctx) =>
      sendJson(ctx.res, 200, { entries: state.proxyLog }),
    )
    .add("DELETE", "/__admin/proxy-log", "Vide le journal du proxy", (ctx) => {
      state.proxyLog = [];
      sendJson(ctx.res, 200, { cleared: true });
    });
}
