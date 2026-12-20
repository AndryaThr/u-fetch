import { badRequest } from "../http.js";

const KEYS = new Set([
  "path",
  "method",
  "query",
  "status",
  "body",
  "headers",
  "delayMs",
  "drop",
  "skip",
  "times",
]);

/** Valide une panne : `path` obligatoire, puis `status` ou `drop: true`. */
export function parseFault(input) {
  if (input === null || typeof input !== "object" || Array.isArray(input)) {
    throw badRequest("une panne doit être un objet JSON");
  }
  for (const key of Object.keys(input)) {
    if (!KEYS.has(key)) throw badRequest(`clé de panne inconnue : ${key}`);
  }
  const { path, method, query = {}, status, body, headers = {}, delayMs = 0 } = input;
  const { drop = false, skip = 0, times = 0 } = input;
  if (typeof path !== "string" || !path.startsWith("/")) {
    throw badRequest("path doit commencer par /");
  }
  if (method !== undefined && typeof method !== "string") throw badRequest("method invalide");
  if (typeof query !== "object" || query === null || Array.isArray(query)) {
    throw badRequest("query doit être un objet");
  }
  if (Object.values(query).some((v) => typeof v !== "string")) {
    throw badRequest("les valeurs de query sont des chaînes");
  }
  if (typeof drop !== "boolean") throw badRequest("drop doit être un booléen");
  if (!drop && !(Number.isInteger(status) && status >= 200 && status <= 599)) {
    throw badRequest("status doit être un entier entre 200 et 599 (ou drop: true)");
  }
  if (typeof headers !== "object" || headers === null || Array.isArray(headers)) {
    throw badRequest("headers doit être un objet");
  }
  for (const [name, n, max] of [
    ["delayMs", delayMs, 60_000],
    ["skip", skip, 1_000_000],
    ["times", times, 1_000_000],
  ]) {
    if (!Number.isInteger(n) || n < 0 || n > max) {
      throw badRequest(`${name} doit être un entier entre 0 et ${max}`);
    }
  }
  return {
    path,
    method: method?.toUpperCase(),
    query,
    status,
    body,
    headers,
    delayMs,
    drop,
    skip,
    times,
  };
}

function pathMatches(pattern, path) {
  return pattern.endsWith("*") ? path.startsWith(pattern.slice(0, -1)) : pattern === path;
}

/**
 * Première panne qui s'applique à la requête, en tenant compte de `skip` et `times`.
 * Chaque correspondance est comptée ; une panne épuisée est retirée.
 */
export function takeFault(state, method, path, query) {
  for (const fault of state.faults) {
    if (!pathMatches(fault.path, path)) continue;
    if (fault.method && fault.method !== method) continue;
    if (Object.entries(fault.query).some(([k, v]) => query.get(k) !== v)) continue;
    fault.matched++;
    if (fault.matched <= fault.skip) continue;
    fault.applied++;
    if (fault.times > 0 && fault.applied >= fault.times) {
      state.faults = state.faults.filter((f) => f !== fault);
    }
    return fault;
  }
  return null;
}
