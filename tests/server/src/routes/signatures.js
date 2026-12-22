import { createHash, createHmac, randomBytes, timingSafeEqual } from "node:crypto";
import { sendJson } from "../http.js";

const OAUTH1 = {
  consumerKey: "ufetch-key",
  consumerSecret: "ufetch-secret",
  token: "ufetch-token",
  tokenSecret: "ufetch-token-secret",
};
const SIGV4 = {
  accessKey: "AKIDEXAMPLE",
  secretKey: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
};
const HAWK_KEY = "ufetch-hawk-key";
const HAWK_ID = "ufetch";
const EDGEGRID = {
  clientToken: "ufetch-client",
  clientSecret: "dWZldGNoLWVkZ2VncmlkLXNlY3JldA==",
  accessToken: "ufetch-access",
  headers: ["x-test"],
};
const JWT_SECRET = "ufetch-jwt-secret";

const ok = (ctx, extra = {}) => sendJson(ctx.res, 200, { ok: true, ...extra });
const no = (ctx, message, expected, actual) =>
  sendJson(ctx.res, 401, { ok: false, error: message, expected, actual });

const encode = (value) =>
  encodeURIComponent(value).replace(
    /[!'()*]/g,
    (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`,
  );
const digest = (algorithm, data) => createHash(algorithm).update(data).digest();
const hmac = (algorithm, key, data) => createHmac(algorithm, key).update(data).digest();

function queryPairs(search) {
  return [...new URLSearchParams(search).entries()];
}

function normalizedParams(pairs) {
  return pairs
    .map(([key, value]) => [encode(key), encode(value)])
    .sort((a, b) =>
      a[0] === b[0] ? (a[1] < b[1] ? -1 : a[1] > b[1] ? 1 : 0) : a[0] < b[0] ? -1 : 1,
    )
    .map(([key, value]) => `${key}=${value}`)
    .join("&");
}

function parseOAuthHeader(header) {
  const fields = {};
  for (const part of header.replace(/^OAuth\s+/i, "").split(",")) {
    const at = part.indexOf("=");
    if (at < 0) continue;
    const key = part.slice(0, at).trim();
    let value = part.slice(at + 1).trim();
    if (value.startsWith('"') && value.endsWith('"')) value = value.slice(1, -1);
    try {
      fields[key] = decodeURIComponent(value);
    } catch {
      fields[key] = value;
    }
  }
  return fields;
}

function verifyOAuth1(ctx) {
  const header = ctx.req.headers.authorization ?? "";
  if (!header.startsWith("OAuth ")) return no(ctx, "OAuth header absent");
  const oauth = parseOAuthHeader(header);
  if (oauth.oauth_consumer_key !== OAUTH1.consumerKey) return no(ctx, "consumer key inconnu");
  if (oauth.oauth_token !== OAUTH1.token) return no(ctx, "token inconnu");
  const pairs = [...queryPairs(ctx.url.search)];
  if ((ctx.req.headers["content-type"] ?? "").startsWith("application/x-www-form-urlencoded")) {
    pairs.push(...new URLSearchParams(ctx.body.toString("utf8")).entries());
  }
  for (const [key, value] of Object.entries(oauth)) {
    if (key === "realm" || key === "oauth_signature") continue;
    pairs.push([key, value]);
  }
  const host = ctx.req.headers.host;
  const scheme = ctx.req.socket.encrypted ? "https" : "http";
  const base = `${ctx.req.method.toUpperCase()}&${encode(`${scheme}://${host}${ctx.url.pathname}`)}&${encode(normalizedParams(pairs))}`;
  const key = `${encode(OAUTH1.consumerSecret)}&${encode(OAUTH1.tokenSecret)}`;
  const method = (oauth.oauth_signature_method ?? "HMAC-SHA1").toLowerCase();
  let expected;
  if (method === "plaintext") expected = key;
  else if (method === "hmac-sha1") expected = hmac("sha1", key, base).toString("base64");
  else if (method === "hmac-sha256") expected = hmac("sha256", key, base).toString("base64");
  else return no(ctx, `signature_method non géré par le vérificateur: ${method}`);
  return expected === oauth.oauth_signature
    ? ok(ctx, { signature: expected })
    : no(ctx, "signature OAuth 1 incorrecte", expected, oauth.oauth_signature);
}

function awsEncode(value) {
  return encodeURIComponent(value).replace(
    /[!'()*]/g,
    (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`,
  );
}

function awsCanonicalQuery(search) {
  const pairs = [...new URLSearchParams(search).entries()]
    .map(([key, value]) => [awsEncode(key), awsEncode(value)])
    .sort((a, b) =>
      a[0] === b[0] ? (a[1] < b[1] ? -1 : a[1] > b[1] ? 1 : 0) : a[0] < b[0] ? -1 : 1,
    );
  return pairs.map(([key, value]) => `${key}=${value}`).join("&");
}

function verifySigV4(ctx) {
  const header = ctx.req.headers.authorization ?? "";
  const match =
    /^AWS4-HMAC-SHA256\s+Credential=([^,]+),\s*SignedHeaders=([^,]+),\s*Signature=([0-9a-f]{64})$/.exec(
      header,
    );
  if (!match) return no(ctx, "en-tête SigV4 invalide");
  const [, credential, signedHeaders, signature] = match;
  const parts = credential.split("/");
  if (parts.length !== 5 || parts[0] !== SIGV4.accessKey || parts[4] !== "aws4_request")
    return no(ctx, "credential SigV4 invalide");
  const [, date, region, service] = parts;
  const amzDate = ctx.req.headers["x-amz-date"] ?? "";
  if (!amzDate.startsWith(date)) return no(ctx, "date SigV4 incohérente");
  const names = signedHeaders.split(";");
  const canonicalHeaders = names
    .map((name) => {
      const raw = ctx.req.headers[name];
      const value = Array.isArray(raw) ? raw.join(", ") : (raw ?? "");
      return `${name}:${value.trim().replace(/\s+/g, " ")}\n`;
    })
    .join("");
  const payloadHash = digest("sha256", ctx.body).toString("hex");
  const canonical = [
    ctx.req.method.toUpperCase(),
    ctx.url.pathname || "/",
    awsCanonicalQuery(ctx.url.search),
    canonicalHeaders,
    signedHeaders,
    payloadHash,
  ].join("\n");
  const scope = `${date}/${region}/${service}/aws4_request`;
  const stringToSign = `AWS4-HMAC-SHA256\n${amzDate}\n${scope}\n${digest("sha256", canonical).toString("hex")}`;
  let key = hmac("sha256", `AWS4${SIGV4.secretKey}`, date);
  key = hmac("sha256", key, region);
  key = hmac("sha256", key, service);
  key = hmac("sha256", key, "aws4_request");
  const expected = hmac("sha256", key, stringToSign).toString("hex");
  return expected === signature
    ? ok(ctx, { signature: expected })
    : no(ctx, "signature SigV4 incorrecte", expected, signature);
}

function fields(header) {
  const out = {};
  for (const part of header.split(",")) {
    const at = part.indexOf("=");
    if (at < 0) continue;
    const key = part.slice(0, at).trim();
    let value = part.slice(at + 1).trim();
    if (value.startsWith('"') && value.endsWith('"')) value = value.slice(1, -1);
    out[key] = value;
  }
  return out;
}

function verifyHawk(ctx) {
  const header = ctx.req.headers.authorization ?? "";
  if (!header.startsWith("Hawk ")) return no(ctx, "en-tête Hawk absent");
  const f = fields(header.slice(5));
  if (f.id !== HAWK_ID) return no(ctx, "id Hawk inconnu");
  const full = new URL(ctx.req.url, `http://${ctx.req.headers.host}`);
  const host = full.hostname;
  const port = full.port || (full.protocol === "https:" ? "443" : "80");
  let hash = "";
  if (ctx.body.length > 0) {
    const media = (ctx.req.headers["content-type"] ?? "").split(";")[0].trim().toLowerCase();
    const payload = `hawk.1.payload\n${media}\n${ctx.body.toString("utf8")}\n`;
    hash = digest("sha256", payload).toString("base64");
  }
  const normalized = `hawk.1.header\n${f.ts}\n${f.nonce}\n${ctx.req.method.toUpperCase()}\n${ctx.url.pathname}${ctx.url.search}\n${host}\n${port}\n${hash}\n${f.ext ?? ""}\n`;
  const expected = hmac("sha256", HAWK_KEY, normalized).toString("base64");
  return expected === f.mac
    ? ok(ctx, { mac: expected })
    : no(ctx, "MAC Hawk incorrect", expected, f.mac);
}

function edgeCanonicalHeaders(ctx) {
  const out = [];
  for (const name of EDGEGRID.headers) {
    const raw = ctx.req.headers[name];
    if (!raw || !raw.trim()) continue;
    out.push(`${name}:${raw.trim().replace(/\s+/g, " ")}`);
  }
  return out.join("\t");
}

function verifyEdgeGrid(ctx) {
  const header = ctx.req.headers.authorization ?? "";
  if (!header.startsWith("EG1-HMAC-SHA256 ")) return no(ctx, "en-tête EdgeGrid absent");
  const f = Object.fromEntries(
    [...header.matchAll(/([a-zA-Z_]+)=([^;]+)/g)].map((m) => [m[1], m[2]]),
  );
  if (f.client_token !== EDGEGRID.clientToken || f.access_token !== EDGEGRID.accessToken)
    return no(ctx, "jetons EdgeGrid inconnus");
  if (!f.timestamp || !f.signature) return no(ctx, "champs EdgeGrid manquants");
  const prefix = header.slice(0, header.indexOf("signature="));
  const scheme = ctx.req.socket.encrypted ? "https" : "http";
  const host = ctx.req.headers.host;
  const contentHash =
    ctx.req.method === "POST" && ctx.body.length
      ? digest("sha256", ctx.body.subarray(0, 131072)).toString("base64")
      : "";
  const data = [
    ctx.req.method.toUpperCase(),
    scheme,
    host,
    `${ctx.url.pathname}${ctx.url.search}`,
    edgeCanonicalHeaders(ctx),
    contentHash,
    prefix,
  ].join("\t");
  const signingKey = hmac("sha256", EDGEGRID.clientSecret, f.timestamp).toString("base64");
  const expected = hmac("sha256", signingKey, data).toString("base64");
  return expected === f.signature
    ? ok(ctx, { signature: expected })
    : no(ctx, "signature EdgeGrid incorrecte", expected, f.signature);
}

function verifyJwt(ctx) {
  const match = /^Bearer\s+(.+)$/i.exec(ctx.req.headers.authorization ?? "");
  if (!match) return no(ctx, "Bearer JWT absent");
  const token = match[1];
  const parts = token.split(".");
  if (parts.length !== 3) return no(ctx, "JWT mal formé");
  const [body, signature] = [parts[0] + "." + parts[1], parts[2]];
  const expected = hmac("sha256", JWT_SECRET, body).toString("base64url");
  const a = Buffer.from(signature);
  const b = Buffer.from(expected);
  if (a.length !== b.length || !timingSafeEqual(a, b))
    return no(ctx, "signature JWT incorrecte", expected, signature);
  let header;
  let payload;
  try {
    header = JSON.parse(Buffer.from(parts[0], "base64url").toString("utf8"));
    payload = JSON.parse(Buffer.from(parts[1], "base64url").toString("utf8"));
  } catch {
    return no(ctx, "JWT JSON invalide");
  }
  if (header.alg !== "HS256") return no(ctx, "algorithme JWT inattendu");
  return ok(ctx, { header, payload });
}

const NTLM = {
  username: "ada",
  domain: "UFETCH",
  // MD4 de « Passw0rd » en UTF-16LE (MS-NLMP §3.3.1) ; Node n'offre plus MD4.
  ntHash: Buffer.from("a87f3a337d73085c45f9416be5787d86", "hex"),
};
const utf16 = (text) => Buffer.from(text, "utf16le");
/** Défi envoyé sur chaque connexion : NTLM authentifie la connexion TCP. */
const challenges = new WeakMap();

function ntlmChallenge(nonce) {
  const target = utf16(NTLM.domain);
  const pair = (id, value) => {
    const head = Buffer.alloc(4);
    head.writeUInt16LE(id, 0);
    head.writeUInt16LE(value.length, 2);
    return Buffer.concat([head, value]);
  };
  const info = Buffer.concat([pair(2, target), pair(1, utf16("SERVER")), pair(0, Buffer.alloc(0))]);
  const head = Buffer.alloc(48);
  head.write("NTLMSSP\0", 0, "latin1");
  head.writeUInt32LE(2, 8);
  const field = (at, length, offset) => {
    head.writeUInt16LE(length, at);
    head.writeUInt16LE(length, at + 2);
    head.writeUInt32LE(offset, at + 4);
  };
  field(12, target.length, 48);
  // Unicode, cible, NTLM, signature étendue, informations sur la cible.
  head.writeUInt32LE(0x00890205, 20);
  nonce.copy(head, 24);
  field(40, info.length, 48 + target.length);
  return Buffer.concat([head, target, info]);
}

/** NTLMv2 (MS-NLMP §3.3.2) : défi puis vérification de la réponse. */
function verifyNtlm(ctx) {
  const refuse = (token, message, expected, actual) => {
    ctx.res.setHeader("WWW-Authenticate", token ? `NTLM ${token.toString("base64")}` : "NTLM");
    return no(ctx, message, expected, actual);
  };
  const match = /^NTLM (.+)$/.exec(ctx.req.headers.authorization ?? "");
  if (!match) return refuse(null, "en-tête NTLM absent");
  const message = Buffer.from(match[1], "base64");
  if (message.length < 12 || message.toString("latin1", 0, 8) !== "NTLMSSP\0")
    return refuse(null, "message NTLM mal formé");
  if (message.readUInt32LE(8) === 1) {
    const nonce = randomBytes(8);
    challenges.set(ctx.req.socket, nonce);
    return refuse(ntlmChallenge(nonce), "défi NTLM");
  }
  const nonce = challenges.get(ctx.req.socket);
  challenges.delete(ctx.req.socket);
  if (!nonce || message.length < 52) return refuse(null, "réponse NTLM sans défi");
  const field = (at) => {
    const start = message.readUInt32LE(at + 4);
    return message.subarray(start, start + message.readUInt16LE(at));
  };
  const response = field(20);
  const domain = field(28).toString("utf16le");
  const username = field(36).toString("utf16le");
  if (username !== NTLM.username || domain !== NTLM.domain)
    return refuse(
      null,
      "compte NTLM inconnu",
      `${NTLM.domain}\\${NTLM.username}`,
      `${domain}\\${username}`,
    );
  const key = hmac("md5", NTLM.ntHash, utf16(username.toUpperCase() + domain));
  const expected = hmac("md5", key, Buffer.concat([nonce, response.subarray(16)]));
  const proof = response.subarray(0, 16);
  return proof.length === 16 && timingSafeEqual(proof, expected)
    ? ok(ctx, { username, domain })
    : refuse(null, "réponse NTLMv2 incorrecte");
}

/** Vérifie les signatures avancées en recalculant côté serveur (plan 28). */
export function signatureRoutes(router) {
  router
    .add("ANY", "/verify/oauth1", "Vérifie une signature OAuth 1.0a", verifyOAuth1)
    .add("ANY", "/verify/sigv4", "Vérifie une signature AWS SigV4", verifySigV4)
    .add("ANY", "/verify/hawk", "Vérifie un MAC Hawk", verifyHawk)
    .add("ANY", "/verify/edgegrid", "Vérifie une signature Akamai EdgeGrid", verifyEdgeGrid)
    .add("ANY", "/verify/jwt", "Vérifie un JWT HS256", verifyJwt)
    .add("ANY", "/verify/ntlm", "Vérifie une connexion NTLMv2", verifyNtlm);
}
