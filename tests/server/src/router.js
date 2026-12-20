/**
 * Routeur minimal : `METHOD /chemin/:param/*`, avec description pour l'index (GET /).
 * `ANY` accepte toutes les méthodes, une route `GET` répond aussi à `HEAD` ; `*` capture
 * le reste du chemin dans `params.rest`.
 */
export class Router {
  routes = [];

  add(method, path, description, handler) {
    const parts = path.split("/").filter(Boolean);
    this.routes.push({ method, path, description, parts, handler });
    return this;
  }

  match(method, pathname) {
    const segments = pathname.split("/").filter(Boolean);
    let allowed = false;
    for (const route of this.routes) {
      const params = matchParts(route.parts, segments);
      if (!params) continue;
      const head = method === "HEAD" && route.method === "GET";
      if (route.method === "ANY" || route.method === method || head) return { route, params };
      allowed = true;
    }
    return allowed ? { methodNotAllowed: true } : null;
  }

  describe() {
    return this.routes.map(({ method, path, description }) => ({ method, path, description }));
  }
}

function matchParts(parts, segments) {
  const params = {};
  for (let i = 0; i < parts.length; i++) {
    const part = parts[i];
    if (part === "*") {
      params.rest = segments.slice(i).map(decodeURIComponent).join("/");
      return params;
    }
    const segment = segments[i];
    if (segment === undefined) return null;
    if (part.startsWith(":")) params[part.slice(1)] = decodeURIComponent(segment);
    else if (part !== segment) return null;
  }
  return segments.length === parts.length ? params : null;
}
