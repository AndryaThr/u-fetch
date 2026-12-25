import { createServer } from "node:http";
import { existsSync, readFileSync, statSync } from "node:fs";
import { extname, join, normalize, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const DIST = join(dirname(fileURLToPath(import.meta.url)), "..", "dist");
const PORT = Number(process.env.PORT ?? 4174);
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".svg": "image/svg+xml",
  ".ico": "image/x-icon",
  ".json": "application/json",
  ".png": "image/png",
  ".xml": "application/xml",
  ".txt": "text/plain; charset=utf-8",
};

createServer((request, response) => {
  const url = decodeURIComponent((request.url ?? "/").split("?")[0]);
  let path = join(DIST, normalize(url));
  if (!path.startsWith(DIST)) {
    response.writeHead(403).end();
    return;
  }
  if (existsSync(path) && statSync(path).isDirectory()) path = join(path, "index.html");
  if (!existsSync(path)) path = join(DIST, "404.html");
  response.writeHead(existsSync(path) ? 200 : 404, {
    "content-type": TYPES[extname(path)] ?? "application/octet-stream",
  });
  response.end(readFileSync(path));
}).listen(PORT, "localhost", () => console.log(`docs: http://localhost:${PORT}`));
