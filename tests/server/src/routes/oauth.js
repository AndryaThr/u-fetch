import { createHash, randomBytes } from "node:crypto";
import { sendJson } from "../http.js";
import { userOf } from "./auth.js";

const CLIENTS = {
  "public-client": { secret: null, pkce: true },
  "demo-client": { secret: "demo-secret", pkce: false },
};
const DEVICE_GRANT = "urn:ietf:params:oauth:grant-type:device_code"; // RFC 8628
const USERS = { demo: "demo", ada: "lovelace" };

function error(ctx, status, code, message) {
  sendJson(ctx.res, status, { error: code, error_description: message });
}

function form(ctx) {
  return new URLSearchParams(ctx.body.toString("utf8"));
}

function client(ctx, id, secret) {
  const known = CLIENTS[id];
  if (!known) {
    error(ctx, 400, "invalid_client", "client inconnu");
    return undefined;
  }
  if (known.secret !== null && known.secret !== secret) {
    error(ctx, 401, "invalid_client", "secret client invalide");
    return undefined;
  }
  return known;
}

/** Identifiants du client : formulaire, ou en-tête Basic (RFC 6749 §2.3.1). */
function credentials(ctx, body) {
  const [, encoded] = /^Basic (.+)$/i.exec(ctx.req.headers.authorization ?? "") ?? [];
  if (!encoded) return [body.get("client_id") ?? "", body.get("client_secret") ?? undefined];
  const pair = Buffer.from(encoded, "base64").toString("utf8");
  const decode = (text) => decodeURIComponent(text.replaceAll("+", " "));
  const at = pair.indexOf(":");
  return [decode(pair.slice(0, at)), decode(pair.slice(at + 1)) || undefined];
}

function issueTokens(ctx, username, scope, clientId, refresh = true) {
  ctx.state.oauthSeq += 1;
  const accessToken = `access-${ctx.state.oauthSeq}-${randomBytes(5).toString("hex")}`;
  const ttl = ctx.state.config.tokenTtlMs;
  ctx.state.tokens.set(accessToken, { username, expiresAt: Date.now() + ttl });
  let refreshToken;
  if (refresh) {
    refreshToken = `refresh-${ctx.state.oauthSeq}-${randomBytes(5).toString("hex")}`;
    ctx.state.oauthRefresh.set(refreshToken, { username, scope, clientId });
  }
  return {
    access_token: accessToken,
    token_type: "Bearer",
    expires_in: Math.ceil(ttl / 1000),
    ...(refreshToken ? { refresh_token: refreshToken } : {}),
    ...(scope ? { scope } : {}),
  };
}

function authorize(ctx) {
  const q = ctx.url.searchParams;
  const clientId = q.get("client_id") ?? "";
  if (!client(ctx, clientId, undefined)) return;
  const redirect = q.get("redirect_uri");
  if (!redirect) return error(ctx, 400, "invalid_request", "redirect_uri requis");
  const type = q.get("response_type") ?? "code";
  const state = q.get("state") ?? "";
  const scope = q.get("scope") ?? "";
  if (type === "token") {
    const tokens = issueTokens(ctx, "demo", scope, clientId, false);
    const target = new URL(redirect);
    target.hash = new URLSearchParams({
      access_token: tokens.access_token,
      token_type: "Bearer",
      expires_in: String(tokens.expires_in),
      state,
    }).toString();
    return ctx.res.writeHead(302, { location: target.toString() }).end();
  }
  if (type !== "code") return error(ctx, 400, "unsupported_response_type", type);
  ctx.state.oauthSeq += 1;
  const code = `code-${ctx.state.oauthSeq}-${randomBytes(5).toString("hex")}`;
  ctx.state.oauthCodes.set(code, {
    clientId,
    redirectUri: redirect,
    challenge: q.get("code_challenge"),
    scope,
  });
  const target = new URL(redirect);
  target.searchParams.set("code", code);
  target.searchParams.set("state", state);
  ctx.res.writeHead(302, { location: target.toString() }).end();
}

function token(ctx) {
  const body = form(ctx);
  const grant = body.get("grant_type") ?? "";
  const [clientId, clientSecret] = credentials(ctx, body);
  const known = client(ctx, clientId, clientSecret);
  if (!known) return;
  let username = "demo";
  let scope = body.get("scope") ?? "";
  const refresh = grant !== "client_credentials";
  if (grant === "authorization_code") {
    const code = body.get("code") ?? "";
    const record = ctx.state.oauthCodes.get(code);
    if (!record) return error(ctx, 400, "invalid_grant", "code inconnu ou déjà utilisé");
    ctx.state.oauthCodes.delete(code);
    if (record.clientId !== clientId || record.redirectUri !== body.get("redirect_uri")) {
      return error(ctx, 400, "invalid_grant", "code, client ou redirect_uri incorrect");
    }
    if (known.pkce) {
      const verifier = body.get("code_verifier") ?? "";
      const challenge = createHash("sha256").update(verifier).digest("base64url");
      if (!record.challenge || challenge !== record.challenge) {
        return error(ctx, 400, "invalid_grant", "PKCE invalide");
      }
    } else if (body.get("code_verifier")) {
      return error(ctx, 400, "invalid_grant", "PKCE non demandé");
    }
    scope = record.scope || scope;
  } else if (grant === "client_credentials") {
    if (clientId === "public-client") return error(ctx, 400, "invalid_client", "client public");
  } else if (grant === "password") {
    const u = body.get("username") ?? "";
    if (USERS[u] !== (body.get("password") ?? "")) {
      return error(ctx, 400, "invalid_grant", "identifiants invalides");
    }
    username = u;
  } else if (grant === "refresh_token") {
    const refresh = body.get("refresh_token") ?? "";
    const record = ctx.state.oauthRefresh.get(refresh);
    if (!record) return error(ctx, 400, "invalid_grant", "refresh_token inconnu");
    if (clientId !== record.clientId) {
      return error(ctx, 400, "invalid_grant", "client incorrect");
    }
    ctx.state.oauthRefresh.delete(refresh);
    username = record.username;
    scope = record.scope;
    sendJson(ctx.res, 200, issueTokens(ctx, username, scope, clientId, true));
    return;
  } else if (grant === DEVICE_GRANT) {
    const deviceCode = body.get("device_code") ?? "";
    const record = ctx.state.oauthDevices.get(deviceCode);
    if (!record) return error(ctx, 400, "invalid_grant", "device_code inconnu");
    if (record.pending > 0) {
      record.pending -= 1;
      return error(ctx, 400, "authorization_pending", "en attente de l'utilisateur");
    }
    ctx.state.oauthDevices.delete(deviceCode);
    username = record.username;
    scope = record.scope;
  } else {
    return error(ctx, 400, "unsupported_grant_type", grant);
  }
  sendJson(ctx.res, 200, issueTokens(ctx, username, scope, clientId, refresh));
}

function refreshToken(ctx) {
  const body = form(ctx);
  if (!body.get("grant_type")) body.set("grant_type", "refresh_token");
  const refresh = body.get("refresh_token") ?? "";
  const record = ctx.state.oauthRefresh.get(refresh);
  if (!record) return error(ctx, 400, "invalid_grant", "refresh_token inconnu");
  const clientId = body.get("client_id") ?? record.clientId;
  const known = client(ctx, clientId, body.get("client_secret") ?? undefined);
  if (!known) return;
  if (clientId !== record.clientId) return error(ctx, 400, "invalid_grant", "client incorrect");
  ctx.state.oauthRefresh.delete(refresh);
  sendJson(ctx.res, 200, issueTokens(ctx, record.username, record.scope, clientId, true));
}

function deviceCode(ctx) {
  const body = form(ctx);
  const clientId = body.get("client_id") ?? "";
  if (!client(ctx, clientId, undefined)) return;
  ctx.state.oauthSeq += 1;
  const device = `device-${ctx.state.oauthSeq}-${randomBytes(5).toString("hex")}`;
  const user = randomBytes(4).toString("hex").toUpperCase();
  ctx.state.oauthDevices.set(device, {
    username: "demo",
    scope: body.get("scope") ?? "",
    clientId,
    // Portée `pending` : l'utilisateur ne valide qu'après deux interrogations.
    pending: (body.get("scope") ?? "").split(" ").includes("pending") ? 2 : 0,
  });
  sendJson(ctx.res, 200, {
    device_code: device,
    user_code: `${user.slice(0, 4)}-${user.slice(4)}`,
    verification_uri: `http://${ctx.req.headers.host}/oauth/device`,
    expires_in: 600,
    interval: 0,
  });
}

/** Révocation (RFC 7009) : 200 même si le jeton est inconnu. */
function revoke(ctx) {
  const body = form(ctx);
  const [clientId, clientSecret] = credentials(ctx, body);
  if (!client(ctx, clientId, clientSecret)) return;
  const value = body.get("token") ?? "";
  ctx.state.tokens.delete(value);
  ctx.state.oauthRefresh.delete(value);
  sendJson(ctx.res, 200, {});
}

/** OAuth 2.0 : autorisation automatique, jetons, refresh, userinfo, appareil. */
export function oauthRoutes(router) {
  router
    .add(
      "GET",
      "/oauth/authorize",
      "Autorisation automatique (code + PKCE ou implicite)",
      authorize,
    )
    .add("POST", "/oauth/token", "Échange de jeton (tous les flux)", token)
    .add("POST", "/oauth/revoke", "Révoque un jeton (RFC 7009)", revoke)
    .add("POST", "/auth/refresh", "Rafraîchit un jeton OAuth 2", refreshToken)
    .add("GET", "/oauth/userinfo", "Profil porté par le jeton d'accès", (ctx) => {
      const username = userOf(ctx);
      if (!username) return sendJson(ctx.res, 401, { error: "invalid_token" });
      sendJson(ctx.res, 200, {
        sub: username,
        username,
        name: username === "ada" ? "Ada Lovelace" : "Demo",
      });
    })
    .add(
      "POST",
      "/oauth/device/code",
      "Début de flux appareil (validation automatique)",
      deviceCode,
    )
    .add("GET", "/oauth/device", "Page de validation automatique du flux appareil", (ctx) =>
      sendJson(ctx.res, 200, { approved: true }),
    );
}
