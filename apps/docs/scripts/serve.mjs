// Aperçu de `dist/` sur cet ordinateur seulement, compressé comme en ligne.
import { existsSync, readFileSync, statSync } from "node:fs";
import { createServer, request as ask } from "node:http";
import { dirname, extname, join, normalize, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const DIST = join(dirname(fileURLToPath(import.meta.url)), "..", "dist");
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".md": "text/markdown; charset=utf-8",
  ".txt": "text/plain; charset=utf-8",
  ".json": "application/json",
  ".webmanifest": "application/manifest+json",
  ".xml": "application/xml",
  ".svg": "image/svg+xml",
  ".wasm": "application/wasm",
  ".ico": "image/x-icon",
  ".png": "image/png",
  ".webp": "image/webp",
  ".woff2": "font/woff2",
};
const BINARY = new Set([".ico", ".png", ".webp", ".woff2"]);

const NGINX = readFileSync(join(DIST, "..", "..", "..", "deploy", "nginx.conf"), "utf8");
/** Tables `map $uri $nom` de `deploy/nginx.conf`. */
const maps = new Map(
  [...NGINX.matchAll(/^map \$uri (\$\w+) \{\n([^}]*)\}/gm)].map(([, name, body]) => [
    name,
    [...body.matchAll(/^\s*([^\s#]+)\s+"(.*)";$/gm)].map(([, key, value]) => [key, value]),
  ]),
);
const HEADERS = [
  ...NGINX.slice(NGINX.indexOf("listen 443"), NGINX.indexOf("location / { try_files")).matchAll(
    /add_header (\S+)\s+(?:"([^"]*)"|(\$\w+)) always;/g,
  ),
];

/** En-têtes que nginx donne à `uri` : une valeur exacte, sinon le premier motif. */
export function headersOf(uri) {
  const headers = {};
  for (const [, name, fixed, variable] of HEADERS) {
    const rows = maps.get(variable) ?? [["default", fixed]];
    const row =
      rows.find(([key]) => key === uri) ??
      rows.find(([key]) => key.startsWith("~") && new RegExp(key.slice(1)).test(uri)) ??
      rows.find(([key]) => key === "default");
    if (row[1]) headers[name.toLowerCase()] = row[1];
  }
  return headers;
}

/** Passe une demande à `u-fetch-api`, comme le serveur web en ligne. */
function forward(target, request, response) {
  const headers = { ...request.headers, "x-forwarded-for": request.socket.remoteAddress };
  const { method, url } = request;
  const next = ask(`${target}${url}`, { method, headers }, (answer) => {
    response.writeHead(answer.statusCode, answer.headers);
    answer.pipe(response);
  });
  next.on("error", () => response.writeHead(502).end());
  request.pipe(next);
}

/**
 * Sert `dist` sur `port` (0 : un port libre) ; rend le serveur une fois prêt.
 * `api()` : adresse de `u-fetch-api`, si ce serveur tourne.
 */
export function serve(port = 0, dist = DIST, api = () => undefined) {
  const server = createServer((request, response) => {
    if (api() && request.url.startsWith("/api/")) {
      forward(api(), request, response);
      return;
    }
    let url;
    try {
      url = decodeURIComponent((request.url ?? "/").split("?")[0]);
    } catch {
      response.writeHead(400).end();
      return;
    }
    let path = join(dist, normalize(url));
    if (path !== dist && !path.startsWith(dist + sep)) {
      response.writeHead(403).end();
      return;
    }
    if (existsSync(path) && statSync(path).isDirectory()) {
      if (!url.endsWith("/")) {
        response.writeHead(301, { location: `${url}/` }).end();
        return;
      }
      path = join(path, "index.html");
    }
    const found = existsSync(path);
    if (!found) path = join(dist, "404.html");
    const type = extname(path);
    const zip = !BINARY.has(type) && /\bgzip\b/.test(request.headers["accept-encoding"] ?? "");
    const body = readFileSync(path);
    response.writeHead(found ? 200 : 404, {
      "content-type": TYPES[type] ?? "application/octet-stream",
      ...headersOf(url),
      ...(zip && { "content-encoding": "gzip" }),
    });
    response.end(zip ? gzipSync(body) : body);
  });
  return new Promise((ready) => server.listen(port, "localhost", () => ready(server)));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const server = await serve(Number(process.env.PORT ?? 4174));
  console.log(`docs: http://localhost:${server.address().port}`);
}
