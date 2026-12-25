/**
 * Synchronisation URL ↔ paramètres (plan 13) : fonctions pures, sans DOM.
 * La ligne de requête brute reste la source de vérité quand on édite l'URL ;
 * quand on édite la table, l'URL est reconstruite à partir des lignes actives.
 */

export interface UrlParam {
  name: string;
  value?: string;
  enabled?: boolean;
  description?: string;
  [key: string]: unknown;
}

/** URL découpée : `base` (sans `?`), `query` (`null` si aucun `?`) et `hash` (`#…` ou vide). */
export interface UrlParts {
  base: string;
  query: string | null;
  hash: string;
}

export function splitUrl(url: string): UrlParts {
  const hashAt = url.indexOf("#");
  const beforeHash = hashAt < 0 ? url : url.slice(0, hashAt);
  const hash = hashAt < 0 ? "" : url.slice(hashAt);
  const queryAt = beforeHash.indexOf("?");
  return queryAt < 0
    ? { base: beforeHash, query: null, hash }
    : { base: beforeHash.slice(0, queryAt), query: beforeHash.slice(queryAt + 1), hash };
}

function decode(text: string): string {
  try {
    return decodeURIComponent(text.replaceAll("+", " "));
  } catch {
    return text.replaceAll("+", " ");
  }
}

/** Encode un texte, sauf ses variables `{{…}}`, remplacées à l'envoi. */
function encode(text: string): string {
  return text
    .split(/(\{\{.*?\}\})/)
    .map((part, index) =>
      index % 2
        ? part
        : encodeURIComponent(part).replace(
            /[!'()*]/g,
            (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`,
          ),
    )
    .join("");
}

/**
 * Lignes de la table des paramètres tirées de la requête de l'URL. Les lignes
 * désactivées de `previous`, que l'URL ne montre pas, gardent leur place.
 */
export function paramsFromUrl(url: string, previous: readonly UrlParam[] = []): UrlParam[] {
  const { query } = splitUrl(url);
  const unused = previous.filter((row) => row.enabled !== false);
  const rows: UrlParam[] = [];
  for (const pair of (query ?? "").split("&")) {
    if (pair === "") continue;
    const at = pair.indexOf("=");
    const name = decode(at < 0 ? pair : pair.slice(0, at));
    const value = decode(at < 0 ? "" : pair.slice(at + 1));
    const index = unused.findIndex((row) => row.name === name);
    const old = index < 0 ? undefined : unused.splice(index, 1)[0];
    rows.push({ ...old, name, value, enabled: true });
  }
  previous.forEach((row, index) => {
    if (row.enabled === false) rows.splice(index, 0, row);
  });
  return rows;
}

/**
 * Tous les paramètres d'une requête : un fichier peut les ranger dans l'URL, à part,
 * ou les deux. Comme à l'envoi, ceux que l'URL porte seule passent devant.
 */
export function listedParams(url: string, params: readonly UrlParam[] = []): UrlParam[] {
  const listed = (name: string) => params.some((p) => p.enabled !== false && p.name === name);
  return [...paramsFromUrl(url).filter((row) => !listed(row.name)), ...params];
}

/** URL avec tous ses paramètres actifs ; inchangée si elle les porte déjà. */
export function fullUrl(url: string, params: readonly UrlParam[] = []): string {
  const inline = new Set(paramsFromUrl(url).map((row) => row.name));
  const complete = params.every((p) => p.enabled === false || !p.name || inline.has(p.name));
  return complete ? url : urlWithParams(url, listedParams(url, params));
}

/** URL dont la requête est reconstruite depuis les lignes actives (ordre conservé). */
export function urlWithParams(url: string, params: readonly UrlParam[]): string {
  const { base, hash } = splitUrl(url);
  const query = params
    .filter((p) => p.enabled !== false && p.name !== "")
    .map((p) => `${encode(p.name)}=${encode(p.value ?? "")}`)
    .join("&");
  return `${base}${query ? `?${query}` : ""}${hash}`;
}

/** Noms des paramètres de chemin `:nom` présents dans la partie chemin de l'URL. */
export function pathParamNames(url: string): string[] {
  const { base } = splitUrl(url);
  const scheme = base.indexOf("://");
  let start = 0;
  if (scheme >= 0) {
    const slash = base.indexOf("/", scheme + 3);
    start = slash < 0 ? base.length : slash;
  }
  const names: string[] = [];
  for (const match of base.slice(start).matchAll(/\/:([^/]+)/g)) {
    const name = match[1];
    if (name && !names.includes(name)) names.push(name);
  }
  return names;
}

/** Lignes de la table des paramètres de chemin, valeurs existantes conservées. */
export function syncPathParams(url: string, previous: readonly UrlParam[] = []): UrlParam[] {
  return pathParamNames(url).map((name) => {
    const old = previous.find((row) => row.name === name);
    return old ? { ...old, name, enabled: true } : { name, value: "", enabled: true };
  });
}
