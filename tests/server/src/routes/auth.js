import { createHash, randomBytes } from "node:crypto";
import { badRequest, intParam, sendJson } from "../http.js";

/** Utilisateurs de test (plan 04). */
const USERS = { demo: "demo", ada: "lovelace" };
export const API_TOKEN = "test-token";
export const API_KEY = "test-api-key";
const CATEGORIES = [
  "Books",
  "Movies",
  "Electronics",
  "Computers",
  "Games",
  "Tools",
  "Garden",
  "Sports",
];
const DIGEST_REALM = "u-fetch";
const DIGEST_NONCE = "ufetch-nonce";
const DIGEST_OPAQUE = "ufetch-opaque";

const md5 = (text) => createHash("md5").update(text).digest("hex");

/** Produit déterministe dérivé de son id (catalogue partagé avec les plans 26/33). */
export function product(id) {
  const category = CATEGORIES[(id - 1) % CATEGORIES.length];
  return {
    id,
    sku: `SKU-${String(id).padStart(6, "0")}`,
    name: `${category} item ${id}`,
    category,
    price: Math.round(((id * 37) % 100_000) + (id % 100)) / 100,
    stock: (id * 13) % 250,
    createdAt: new Date(Date.UTC(2024, 0, 1) + id * 60_000).toISOString(),
  };
}

function cookieOf(header, name) {
  for (const part of String(header ?? "").split(";")) {
    const at = part.indexOf("=");
    if (at > 0 && part.slice(0, at).trim() === name) return part.slice(at + 1).trim();
  }
  return undefined;
}

function bearerOf(ctx) {
  const header = ctx.req.headers.authorization ?? "";
  const match = /^Bearer\s+(.+)$/i.exec(header);
  return match?.[1];
}

function tokenUser(ctx, token) {
  if (!token) return undefined;
  if (token === API_TOKEN) return "demo";
  const entry = ctx.state.tokens.get(token);
  if (!entry) return undefined;
  if (entry.expiresAt <= Date.now()) {
    ctx.state.tokens.delete(token);
    return undefined;
  }
  return entry.username;
}

/** Utilisateur authentifié par Bearer (ou cookie `session`), sinon undefined. */
export function userOf(ctx) {
  const bearer = tokenUser(ctx, bearerOf(ctx));
  if (bearer) return bearer;
  return tokenUser(ctx, cookieOf(ctx.req.headers.cookie, "session"));
}

function unauthorized(ctx, challenge) {
  const headers = challenge ? { "WWW-Authenticate": challenge } : {};
  sendJson(ctx.res, 401, { code: "unauthorized", message: "Authentification requise" }, headers);
}

function basicCredential(ctx) {
  const header = ctx.req.headers.authorization ?? "";
  if (!header.startsWith("Basic ")) return undefined;
  return Buffer.from(header.slice(6), "base64").toString("utf8");
}

function digestChallenge() {
  return `Digest realm="${DIGEST_REALM}", qop="auth", nonce="${DIGEST_NONCE}", opaque="${DIGEST_OPAQUE}", algorithm=MD5`;
}

function digestFields(header) {
  const fields = {};
  const re = /(\w+)=(?:"([^"]*)"|([^,\s]+))/g;
  let match;
  while ((match = re.exec(header)) !== null) fields[match[1]] = match[2] ?? match[3];
  return fields;
}

/** Routes d'authentification de base (plans 14 et 16). */
export function authRoutes(router) {
  router
    .add("POST", "/auth/login", "demo/demo ou ada/lovelace → jeton + cookie session", (ctx) => {
      let body;
      try {
        body = JSON.parse(ctx.body.toString("utf8") || "{}");
      } catch {
        throw badRequest("body JSON invalide");
      }
      const username = body?.username;
      const password = body?.password;
      if (typeof username !== "string" || typeof password !== "string") {
        throw badRequest("username et password sont requis");
      }
      if (USERS[username] !== password) {
        return sendJson(ctx.res, 401, {
          code: "invalid-credentials",
          message: "Identifiants invalides",
        });
      }
      ctx.state.tokenSeq += 1;
      const token = `session-${ctx.state.tokenSeq}-${randomBytes(4).toString("hex")}`;
      ctx.state.tokens.set(token, {
        username,
        expiresAt: Date.now() + ctx.state.config.tokenTtlMs,
      });
      sendJson(
        ctx.res,
        200,
        { token, tokenType: "Bearer", expiresIn: ctx.state.config.tokenTtlMs, username },
        { "Set-Cookie": `session=${token}; Path=/; HttpOnly; SameSite=Lax` },
      );
    })
    .add("GET", "/auth/me", "Utilisateur courant (Bearer ou cookie session)", (ctx) => {
      const username = userOf(ctx);
      if (!username) return unauthorized(ctx, 'Bearer realm="u-fetch"');
      sendJson(ctx.res, 200, { username });
    })
    .add("GET", "/products", "Catalogue paginé protégé (?page=&size=)", (ctx) => {
      if (!userOf(ctx)) return unauthorized(ctx, 'Bearer realm="u-fetch"');
      const q = ctx.url.searchParams;
      const page = q.has("page") ? intParam("page", q.get("page"), 1, 1_000_000) : 1;
      const size = q.has("size") ? intParam("size", q.get("size"), 1, 100) : 10;
      const total = ctx.state.config.productCount;
      const start = (page - 1) * size + 1;
      const items = [];
      for (let id = start; id < start + size && id <= total; id++) items.push(product(id));
      sendJson(ctx.res, 200, {
        page,
        size,
        total,
        totalPages: Math.ceil(total / size),
        items,
      });
    })
    .add("GET", "/basic-auth/:user/:pass", "HTTP Basic : identifiants dans le chemin", (ctx) => {
      const expected = `Basic ${Buffer.from(`${ctx.params.user}:${ctx.params.pass}`).toString("base64")}`;
      if (basicCredential(ctx) === `${ctx.params.user}:${ctx.params.pass}`) {
        return sendJson(ctx.res, 200, { authenticated: true, user: ctx.params.user });
      }
      void expected;
      return unauthorized(ctx, 'Basic realm="u-fetch"');
    })
    .add("GET", "/bearer", "Bearer : test-token ou jeton de /auth/login", (ctx) => {
      const user = tokenUser(ctx, bearerOf(ctx));
      if (!user) return unauthorized(ctx, 'Bearer realm="u-fetch"');
      sendJson(ctx.res, 200, { authenticated: true, user });
    })
    .add("GET", "/api-key", "Clé d'API : en-tête X-Api-Key ou query api_key", (ctx) => {
      const key = ctx.req.headers["x-api-key"] ?? ctx.url.searchParams.get("api_key");
      if (key !== API_KEY) return unauthorized(ctx);
      sendJson(ctx.res, 200, {
        authenticated: true,
        via: ctx.req.headers["x-api-key"] ? "header" : "query",
      });
    })
    .add("GET", "/digest-auth/:user/:pass", "HTTP Digest (qop auth, MD5)", (ctx) => {
      const challenge = digestChallenge();
      const header = ctx.req.headers.authorization ?? "";
      if (!header.startsWith("Digest ")) return unauthorized(ctx, challenge);
      const f = digestFields(header.slice(7));
      const expectedPassword = USERS[ctx.params.user];
      if (expectedPassword !== ctx.params.pass) return unauthorized(ctx, challenge);
      if (f.username !== ctx.params.user || f.realm !== DIGEST_REALM || f.nonce !== DIGEST_NONCE) {
        return unauthorized(ctx, challenge);
      }
      const uriOk = f.uri === ctx.url.pathname || f.uri === ctx.url.pathname + ctx.url.search;
      if (!uriOk || (f.qop && f.qop !== "auth")) return unauthorized(ctx, challenge);
      const ha1 = md5(`${ctx.params.user}:${DIGEST_REALM}:${expectedPassword}`);
      const ha2 = md5(`${ctx.req.method}:${f.uri}`);
      const expected = f.qop
        ? md5(`${ha1}:${DIGEST_NONCE}:${f.nc}:${f.cnonce}:${f.qop}:${ha2}`)
        : md5(`${ha1}:${DIGEST_NONCE}:${ha2}`);
      if (f.response !== expected) return unauthorized(ctx, challenge);
      sendJson(ctx.res, 200, { authenticated: true, user: ctx.params.user });
    });
}
