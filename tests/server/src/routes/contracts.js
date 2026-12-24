import { sendJson } from "../http.js";

/**
 * Routes `/v2/…` du plan 54 : chacune s'écarte volontairement de son schéma
 * dans `openapi.json` (un type d'écart par route).
 */
export function contractRoutes(router) {
  router
    .add("GET", "/v2/missing", "Contrat : champ `name` manquant", (ctx) =>
      sendJson(ctx.res, 200, { id: 1 }),
    )
    .add("GET", "/v2/type", "Contrat : `id` texte au lieu d'entier", (ctx) =>
      sendJson(ctx.res, 200, { id: "un" }),
    )
    .add("GET", "/v2/status", "Contrat : statut 201 non documenté", (ctx) =>
      sendJson(ctx.res, 201, { ok: true }),
    )
    .add("GET", "/v2/extra", "Contrat : propriété en trop", (ctx) =>
      sendJson(ctx.res, 200, { id: 1, surprise: true }),
    );
}
