// Aperçu de `dist/` sur cet ordinateur seulement, compressé comme en ligne.
import { existsSync, readFileSync, statSync } from "node:fs";
import { createServer } from "node:http";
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

/** Sert `dist` sur `port` (0 : un port libre) ; rend le serveur une fois prêt. */
export function serve(port = 0, dist = DIST) {
  const server = createServer((request, response) => {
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
      "cache-control": url.startsWith("/assets/") ? "max-age=31536000, immutable" : "no-cache",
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
