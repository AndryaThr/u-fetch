import { readFileSync } from "node:fs";
import http from "node:http";
import http2 from "node:http2";
import net from "node:net";
import { describeBody, readBody } from "./body.js";
import { HttpError, sendError, sendJson, sleep } from "./http.js";
import { Router } from "./router.js";
import { adminRoutes } from "./routes/admin.js";
import { basicRoutes } from "./routes/basics.js";
import { authRoutes } from "./routes/auth.js";
import { catalogRoutes } from "./routes/catalog.js";
import { contentRoutes } from "./routes/content.js";
import { contractRoutes } from "./routes/contracts.js";
import { cookiesRoutes } from "./routes/cookies.js";
import { graphqlRoutes } from "./routes/graphql.js";
import { grpcServer } from "./routes/grpc.js";
import { filesRoutes } from "./routes/files.js";
import { httpRoutes } from "./routes/http.js";
import { llmRoutes } from "./routes/llm.js";
import { mcpRoutes } from "./routes/mcp.js";
import { mqttBroker } from "./routes/mqtt.js";
import { openapiRoutes } from "./routes/openapi.js";
import { pagesRoutes } from "./routes/pages.js";
import { productsRoutes } from "./routes/products.js";
import { notesRoutes } from "./routes/notes.js";
import { oauthRoutes } from "./routes/oauth.js";
import { signatureRoutes } from "./routes/signatures.js";
import { soapRoutes } from "./routes/soap.js";
import { socketioRoutes } from "./routes/socketio.js";
import { sseRoutes } from "./routes/sse.js";
import { refuse, wsRoutes } from "./routes/ws.js";
import { takeFault } from "./routes/faults.js";
import { DEFAULT_CONFIG, LOG_BODY_BYTES, State } from "./state.js";

const now = () => performance.timeOrigin + performance.now();

/**
 * Crée le backend de test. `options.config` complète la configuration par défaut.
 * Renvoie `{ listen(port, host) → url, close(), state, router }`.
 */
export function createTestServer(options = {}) {
  const state = new State({ ...DEFAULT_CONFIG, ...options.config });
  const router = new Router();
  router.add("GET", "/", "Liste des routes", (ctx) =>
    sendJson(ctx.res, 200, {
      name: "u-fetch test server",
      routes: [...router.describe(), ...ws.describe(), ...sio.describe()],
    }),
  );
  adminRoutes(router, state);
  basicRoutes(router);
  httpRoutes(router);
  filesRoutes(router);
  authRoutes(router);
  contentRoutes(router);
  cookiesRoutes(router);
  graphqlRoutes(router);
  openapiRoutes(router, state);
  contractRoutes(router);
  catalogRoutes(router);
  pagesRoutes(router);
  productsRoutes(router);
  notesRoutes(router);
  oauthRoutes(router);
  signatureRoutes(router);
  soapRoutes(router);
  sseRoutes(router);
  llmRoutes(router);
  mcpRoutes(router);

  const onRequest = (req, res) => handle(req, res).catch((err) => fail(res, err));
  // Un autre upgrade (`h2c`, proposé par le client HTTP de Java) reste une requête HTTP.
  const shouldUpgradeCallback = (req) => req.headers.upgrade?.toLowerCase() === "websocket";
  const server = http.createServer({ shouldUpgradeCallback }, onRequest);
  const ws = wsRoutes();
  // Socket.IO intercepte lui-même ses requêtes de long-polling et ses upgrades.
  const sio = socketioRoutes(server);
  const onUpgrade = (req, socket, head) => {
    socket.on("error", () => {});
    const url = new URL(req.url, "http://localhost");
    if (url.pathname.startsWith("/sio-polling/")) {
      // Engine.IO ignore l'upgrade sans WebSocket permis ; un proxy, lui, refuse.
      return refuse(socket, 400, "Bad Request", { error: "transport" });
    }
    if (sio.owns(url.pathname) || ws.upgrade(req, socket, head, url)) return;
    refuse(socket, 404, "Not Found", { error: "not-found" });
  };
  server.on("upgrade", onUpgrade);
  // HTTPS : HTTP/2 négocié par ALPN, avec repli HTTP/1.1, certificats de test.
  let secure = null;
  const sessions = new Set();
  const extraServers = [];
  const grpcServers = [];
  const listenGrpc = (tls, port, host) => {
    const server = grpcServer({ tls });
    grpcServers.push(server);
    return server.listen(port, host);
  };

  let broker;
  const listenMqtt = async (transport, port, host) => {
    broker ??= mqttBroker();
    return (await broker).listen(transport, port, host);
  };

  async function handle(req, res) {
    const receivedAt = now();
    const url = new URL(req.url, "http://localhost");
    const admin = url.pathname.startsWith("/__admin");
    const counted = !admin;
    if (counted) state.enter();
    const controller = new AbortController();
    const ctx = {
      req,
      res,
      url,
      params: {},
      state,
      signal: controller.signal,
      body: Buffer.alloc(0),
    };

    res.on("close", () => {
      const aborted = !(res.writableFinished ?? res.writableEnded);
      if (aborted) controller.abort();
      if (admin) return;
      state.leave();
      const { body, bodyEncoding } = describeBody(ctx.body.subarray(0, LOG_BODY_BYTES));
      state.record({
        receivedAt,
        method: req.method,
        path: url.pathname,
        query: Object.fromEntries(url.searchParams),
        headers: req.headers,
        body,
        bodyEncoding,
        bodyTruncated: ctx.body.length > LOG_BODY_BYTES,
        status: res.statusCode,
        durationMs: Math.round((now() - receivedAt) * 1000) / 1000,
        aborted,
      });
    });

    if (state.config.cors && allowOrigin(req, res)) return res.writeHead(204).end();

    ctx.body = await readBody(req);

    if (!admin) {
      const wait = state.rateLimited(Date.now());
      if (wait > 0) {
        const retry = String(Math.ceil(wait / 1000));
        return sendError(res, 429, "rate-limited", "trop de requêtes", { "retry-after": retry });
      }
      const fault = takeFault(state, req.method, url.pathname, url.searchParams);
      if (fault) {
        if (fault.delayMs) await sleep(fault.delayMs, ctx.signal);
        if (fault.drop) return req.socket.destroy();
        if (fault.body === undefined) {
          return sendError(res, fault.status, "injected-fault", "panne injectée", fault.headers);
        }
        return typeof fault.body === "string"
          ? res.writeHead(fault.status, fault.headers).end(fault.body)
          : sendJson(res, fault.status, fault.body, fault.headers);
      }
      if (state.config.latencyMs) await sleep(state.config.latencyMs, ctx.signal);
      if (state.config.failRate && state.random() < state.config.failRate) {
        return sendError(res, 503, "injected-failure", "échec simulé (failRate)");
      }
    }

    const found = router.match(req.method, url.pathname);
    if (!found) return sendError(res, 404, "not-found", `aucune route pour ${url.pathname}`);
    if (found.methodNotAllowed) {
      return sendError(
        res,
        405,
        "method-not-allowed",
        `${req.method} non accepté sur ${url.pathname}`,
      );
    }
    ctx.params = found.params;
    await found.route.handler(ctx);
  }

  return {
    state,
    router,
    listen(port = 0, host = "127.0.0.1") {
      return new Promise((resolve, reject) => {
        server.once("error", reject);
        server.listen(port, host, () => {
          const { port } = server.address();
          resolve(`http://${host}:${port}`);
        });
      });
    },
    /** Écoute en HTTPS (HTTP/2 + HTTP/1.1) ; renvoie l'URL `https://…`. */
    listenTls(port = 0, host = "127.0.0.1") {
      const dir = new URL("../certs/", import.meta.url);
      secure = http2.createSecureServer(
        {
          allowHTTP1: true,
          key: readFileSync(new URL("server.key", dir)),
          cert: readFileSync(new URL("server.crt", dir)),
        },
        onRequest,
      );
      secure.on("upgrade", onUpgrade);
      secure.on("session", (session) => {
        sessions.add(session);
        session.on("close", () => sessions.delete(session));
      });
      return new Promise((resolve, reject) => {
        secure.once("error", reject);
        secure.listen(port, host, () => {
          const { port } = secure.address();
          resolve(`https://${host}:${port}`);
        });
      });
    },
    /** Port TLS dédié qui exige un certificat client signé par la CA de test. */
    listenMtls(port = 0, host = "127.0.0.1") {
      const dir = new URL("../certs/", import.meta.url);
      const tls = http2.createSecureServer(
        {
          allowHTTP1: true,
          key: readFileSync(new URL("server.key", dir)),
          cert: readFileSync(new URL("server.crt", dir)),
          ca: readFileSync(new URL("ca.crt", dir)),
          requestCert: true,
          rejectUnauthorized: true,
        },
        onRequest,
      );
      tls.on("upgrade", onUpgrade);
      return listenExtra(tls, port, host, "https");
    },
    /** Port TLS dont le certificat serveur est expiré. */
    listenExpired(port = 0, host = "127.0.0.1") {
      const dir = new URL("../certs/", import.meta.url);
      const tls = http2.createSecureServer(
        {
          allowHTTP1: true,
          key: readFileSync(new URL("expired.key", dir)),
          cert: readFileSync(new URL("expired.crt", dir)),
        },
        onRequest,
      );
      return listenExtra(tls, port, host, "https");
    },
    /** Port TLS dont le certificat est auto-signé (hors CA de test). */
    listenSelfSigned(port = 0, host = "127.0.0.1") {
      const dir = new URL("../certs/", import.meta.url);
      const tls = http2.createSecureServer(
        {
          allowHTTP1: true,
          key: readFileSync(new URL("selfsigned.key", dir)),
          cert: readFileSync(new URL("selfsigned.crt", dir)),
        },
        onRequest,
      );
      return listenExtra(tls, port, host, "https");
    },
    /** Proxy CONNECT authentifié (proxy/proxy) qui journalise les hôtes. */
    listenProxy(port = 0, host = "127.0.0.1") {
      const proxy = http.createServer((req, res) => {
        res.writeHead(405).end();
      });
      proxy.on("connect", (req, client, head) => {
        const expected = `Basic ${Buffer.from("proxy:proxy").toString("base64")}`;
        if (req.headers["proxy-authorization"] !== expected) {
          client.write(
            'HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm="u-fetch"\r\nContent-Length: 0\r\n\r\n',
          );
          client.end();
          return;
        }
        const target = String(req.url ?? "");
        const at = target.lastIndexOf(":");
        const targetHost = target.slice(0, at).replace(/^\[|\]$/g, "");
        const targetPort = Number(target.slice(at + 1));
        state.proxyLog.push({ host: targetHost, target });
        const upstream = net.connect(targetPort, targetHost, () => {
          client.write("HTTP/1.1 200 Connection Established\r\n\r\n");
          if (head.length) upstream.write(head);
          upstream.pipe(client);
          client.pipe(upstream);
        });
        upstream.on("error", () => client.destroy());
        client.on("error", () => upstream.destroy());
      });
      return listenExtra(proxy, port, host, "http");
    },
    /** Service gRPC en clair ; renvoie `grpc://…`. */
    listenGrpc: (port = 0, host = "127.0.0.1") => listenGrpc(false, port, host),
    /** Service gRPC avec le certificat de test ; renvoie `grpcs://…`. */
    listenGrpcs: (port = 0, host = "127.0.0.1") => listenGrpc(true, port, host),
    /** Broker MQTT ; renvoie `mqtt://…`, `mqtts://…` (certificat de test) ou `ws://…`. */
    listenMqtt: (port = 0, host = "127.0.0.1") => listenMqtt("tcp", port, host),
    listenMqtts: (port = 0, host = "127.0.0.1") => listenMqtt("tls", port, host),
    listenMqttws: (port = 0, host = "127.0.0.1") => listenMqtt("ws", port, host),
    close() {
      for (const server of grpcServers) server.close();
      ws.close();
      sio.close();
      server.closeAllConnections();
      const closing = [new Promise((resolve) => server.close(() => resolve()))];
      if (broker) closing.push(broker.then((running) => running.close()));
      if (secure) {
        for (const session of sessions) session.destroy();
        closing.push(new Promise((resolve) => secure.close(() => resolve())));
      }
      for (const server of extraServers) {
        server.closeAllConnections?.();
        closing.push(new Promise((resolve) => server.close(() => resolve())));
      }
      return Promise.all(closing);
    },
  };

  function listenExtra(server, port, host, protocol) {
    extraServers.push(server);
    return new Promise((resolve, reject) => {
      server.once("error", reject);
      server.listen(port, host, () => {
        const address = server.address();
        resolve(`${protocol}://${host}:${address.port}`);
      });
    });
  }
}

const LOCAL_ORIGIN = /^https?:\/\/(localhost|127\.0\.0\.1|\[::1\])(:\d+)?$/;

/** Ouvre la réponse aux pages de cette machine ; `true` pour un contrôle préalable. */
function allowOrigin(req, res) {
  const { origin } = req.headers;
  if (!origin || !LOCAL_ORIGIN.test(origin)) return false;
  res.setHeader("access-control-allow-origin", origin);
  res.setHeader("access-control-expose-headers", "*");
  res.setHeader("vary", "origin");
  if (req.method !== "OPTIONS" || !req.headers["access-control-request-method"]) return false;
  res.setHeader("access-control-allow-methods", "GET, HEAD, POST, PUT, PATCH, DELETE, OPTIONS");
  const headers = req.headers["access-control-request-headers"];
  if (headers) res.setHeader("access-control-allow-headers", headers);
  return true;
}

function fail(res, err) {
  if (res.headersSent) {
    res.destroy();
    return;
  }
  if (err instanceof HttpError) {
    sendError(res, err.status, err.code, err.message);
  } else {
    console.error(err);
    sendError(res, 500, "internal", "erreur interne du serveur de test");
  }
}
