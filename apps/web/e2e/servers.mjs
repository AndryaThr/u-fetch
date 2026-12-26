// Serveurs des tests du mode direct, tous sur 127.0.0.1.
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { existsSync, readFileSync } from "node:fs";
import http from "node:http";
import https from "node:https";
import { extname, join } from "node:path";

/** HTTP, ou HTTPS avec `tls` (`cert`, `key`). */
async function listen(handler, tls) {
  const server = tls ? https.createServer(tls, handler) : http.createServer(handler);
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  return {
    port: server.address().port,
    async close() {
      if (!server.listening) return;
      server.closeAllConnections();
      server.close();
      await once(server, "close");
    },
  };
}

const TYPES = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
  ".wasm": "application/wasm",
  ".webmanifest": "application/manifest+json",
};

/** Hébergeur de fichiers ordinaire, sous `base` : aucun en-tête de sécurité. */
export const hosting = (dir, base = "/") =>
  listen((request, response) => {
    const { pathname } = new URL(request.url, "http://localhost");
    const path = pathname.slice(base.length) || "index.html";
    const file = join(dir, path);
    if (!pathname.startsWith(base) || !existsSync(file)) return response.writeHead(404).end();
    response.writeHead(200, {
      "Content-Type": TYPES[extname(file)] ?? "application/octet-stream",
    });
    response.end(readFileSync(file));
  });

/** API qui répond ce qu'elle a reçu ; `/open` seul autorise les autres origines. */
export const api = () =>
  listen((request, response) => {
    if (request.url.startsWith("/open")) {
      response.setHeader("Access-Control-Allow-Origin", "*");
      response.setHeader("Access-Control-Allow-Headers", "*, Authorization");
    }
    response.setHeader("Content-Type", "application/json");
    const { pathname, searchParams } = new URL(request.url, "http://localhost");
    if (pathname === "/open/items") {
      // 25 éléments, page par page.
      const [page, size] = ["page", "size"].map((name) => Number(searchParams.get(name)));
      const all = Array.from({ length: 25 }, (_, i) => ({
        id: i + 1,
        kind: i % 2 ? "odd" : "even",
      }));
      response.end(JSON.stringify({ items: all.slice((page - 1) * size, page * size), total: 25 }));
      return;
    }
    if (pathname === "/open/page") {
      // Une image autorisée, après redirection, et une que le serveur refuse à la page.
      response.setHeader("Content-Type", "text/html");
      response.end('<h1>Shop</h1><img alt="a" src="moved"><img alt="b" src="/closed.svg">');
      return;
    }
    if (pathname === "/open/moved") {
      response.writeHead(302, { Location: "/open/dot.svg" }).end();
      return;
    }
    if (pathname.endsWith(".svg")) {
      response.setHeader("Content-Type", "image/svg+xml");
      response.end('<svg xmlns="http://www.w3.org/2000/svg" width="7" height="7"/>');
      return;
    }
    if (pathname === "/open/authorize") {
      // Un fournisseur OAuth qui accepte aussitôt.
      const back = new URL(searchParams.get("redirect_uri"));
      back.searchParams.set("code", "un-code");
      back.searchParams.set("state", searchParams.get("state"));
      response.writeHead(302, { Location: back.href }).end();
      return;
    }
    if (pathname === "/open/token") {
      response.end(JSON.stringify({ access_token: "jeton-oauth", token_type: "Bearer" }));
      return;
    }
    response.end(JSON.stringify({ path: request.url, headers: request.headers }));
  });

/** Dépôts git de `dir` en HTTP ou en HTTPS, pour qui donne `user` et `token`. */
export const gitServer = (dir, user, token, tls) => {
  const backend = join(
    spawnSync("git", ["--exec-path"], { encoding: "utf8" }).stdout.trim(),
    "git-http-backend",
  );
  const expected = `Basic ${Buffer.from(`${user}:${token}`).toString("base64")}`;
  return listen((request, response) => {
    if (request.headers.authorization !== expected) {
      response.writeHead(401, { "WWW-Authenticate": 'Basic realm="git"' }).end();
      return;
    }
    const { pathname, search } = new URL(request.url, "http://localhost");
    const cgi = spawn(backend, {
      stdio: ["pipe", "pipe", "inherit"],
      env: {
        ...process.env,
        GIT_PROJECT_ROOT: dir,
        GIT_HTTP_EXPORT_ALL: "1",
        REMOTE_USER: user,
        REQUEST_METHOD: request.method,
        PATH_INFO: pathname,
        QUERY_STRING: search.slice(1),
        CONTENT_TYPE: request.headers["content-type"] ?? "",
        CONTENT_LENGTH: request.headers["content-length"] ?? "",
        HTTP_CONTENT_ENCODING: request.headers["content-encoding"] ?? "",
        GIT_PROTOCOL: request.headers["git-protocol"] ?? "",
      },
    });
    cgi.stdin.on("error", () => {});
    request.pipe(cgi.stdin);
    const out = [];
    cgi.stdout.on("data", (chunk) => out.push(chunk));
    cgi.on("close", () => {
      const all = Buffer.concat(out);
      const end = all.indexOf("\r\n\r\n");
      let status = 200;
      for (const line of all.subarray(0, end).toString().split("\r\n")) {
        const [name, value] = line.split(/: (.*)/s);
        if (name === "Status") status = Number.parseInt(value, 10);
        else response.setHeader(name, value);
      }
      response.writeHead(status).end(all.subarray(end + 4));
    });
  }, tls);
};
