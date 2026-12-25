import { describeContent } from "../content.js";
import { HttpError, badRequest, intParam, sendJson, sleep, write } from "../http.js";
import { echo } from "./basics.js";

export const MAX_REDIRECTS = 50;
const REDIRECT_STATUSES = [301, 302, 303, 307, 308];

const SOAP_ENVELOPES = {
  1.1: "http://schemas.xmlsoap.org/soap/envelope/",
  1.2: "http://www.w3.org/2003/05/soap-envelope",
};

/** Action SOAP : en-tête `SOAPAction` (1.1) ou paramètre `action` du Content-Type (1.2). */
function soapAction(headers) {
  const type = headers["content-type"] ?? "";
  if (/^\s*application\/soap\+xml/i.test(type)) {
    const match = /;\s*action="?([^";]*)"?/i.exec(type);
    return { version: "1.2", action: match?.[1] };
  }
  if (/^\s*(text|application)\/xml/i.test(type)) {
    const raw = headers.soapaction;
    return { version: "1.1", action: raw?.replace(/^"|"$/g, "") };
  }
  return null;
}

function soapResponse(version, action) {
  const ns = SOAP_ENVELOPES[version];
  const contentType = version === "1.2" ? "application/soap+xml" : "text/xml";
  const body =
    `<?xml version="1.0" encoding="utf-8"?>\n` +
    `<soap:Envelope xmlns:soap="${ns}">\n` +
    `  <soap:Body>\n` +
    `    <EchoResponse><action>${action}</action></EchoResponse>\n` +
    `  </soap:Body>\n` +
    `</soap:Envelope>\n`;
  return { contentType: `${contentType}; charset=utf-8`, body };
}

export function httpRoutes(router) {
  for (const method of ["GET", "POST", "PUT", "PATCH", "DELETE"]) {
    router.add(method, `/${method.toLowerCase()}`, `Echo, ${method} seulement`, (ctx) =>
      sendJson(ctx.res, 200, echo(ctx)),
    );
  }
  router
    .add("GET", "/headers", "Headers reçus", (ctx) =>
      sendJson(ctx.res, 200, { headers: ctx.req.headers }),
    )
    .add("POST", "/upload", "Décrit le body : champs, fichiers, tailles et SHA-256", (ctx) => {
      const content = describeContent(ctx.req.headers["content-type"], ctx.body);
      if (!content) throw badRequest("body vide");
      sendJson(ctx.res, 200, content);
    })
    .add("GET", "/etag/:tag", "304 si If-None-Match vaut l'ETag, sinon 200", (ctx) => {
      const etag = `"${encodeURIComponent(ctx.params.tag)}"`;
      if (ctx.req.headers["if-none-match"] === etag) return ctx.res.writeHead(304, { etag }).end();
      sendJson(ctx.res, 200, { tag: ctx.params.tag }, { etag, "cache-control": "no-cache" });
    })
    .add("ANY", "/redirect/:n", `n redirections 302 (≤ ${MAX_REDIRECTS}) puis /get`, (ctx) => {
      const n = intParam("n", ctx.params.n, 1, MAX_REDIRECTS);
      const location = n === 1 ? "/get" : `/redirect/${n - 1}`;
      ctx.res.writeHead(302, { location, "content-length": 0 }).end();
    })
    .add("ANY", "/redirect-to", "Redirige vers ?url= avec ?status= (301 à 308)", (ctx) => {
      const q = ctx.url.searchParams;
      const url = q.get("url");
      if (!url) throw badRequest("url manquant");
      const status = q.has("status") ? intParam("status", q.get("status"), 301, 308) : 302;
      if (!REDIRECT_STATUSES.includes(status)) throw badRequest("status de redirection invalide");
      ctx.res.writeHead(status, { location: url, "content-length": 0 }).end();
    })
    .add(
      "GET",
      "/drip",
      "?bytes= (≤ 10 Mo) étalés sur ?duration= ms (≤ 60 000), après ?delay= ms",
      async (ctx) => {
        const q = ctx.url.searchParams;
        const get = (name, fallback, max) =>
          q.has(name) ? intParam(name, q.get(name), 0, max) : fallback;
        const bytes = get("bytes", 10, 10 * 1024 * 1024);
        const duration = get("duration", 2000, 60_000);
        const delay = get("delay", 0, 60_000);
        await sleep(delay, ctx.signal);
        if (ctx.signal.aborted) return;
        ctx.res.writeHead(200, {
          "content-type": "application/octet-stream",
          "content-length": bytes,
        });
        const steps = Math.max(1, Math.min(bytes, 100));
        let sent = 0;
        for (let i = 1; i <= steps; i++) {
          const target = Math.round((bytes * i) / steps);
          if (!(await write(ctx.res, Buffer.alloc(target - sent, 0x2a)))) return;
          sent = target;
          if (i < steps) await sleep(duration / steps, ctx.signal);
          if (ctx.signal.aborted) return;
        }
        ctx.res.end();
      },
    )
    .add("POST", "/soap/raw", "Enveloppe SOAP 1.1 ou 1.2 ; exige l'action", (ctx) => {
      const soap = soapAction(ctx.req.headers);
      if (!soap) throw new HttpError(415, "unsupported-media-type", "Content-Type SOAP attendu");
      if (!soap.action) throw badRequest("action SOAP manquante");
      if (!ctx.body.toString("utf8").includes(SOAP_ENVELOPES[soap.version])) {
        throw badRequest(`enveloppe SOAP ${soap.version} attendue`);
      }
      const { contentType, body } = soapResponse(soap.version, soap.action);
      ctx.res
        .writeHead(200, { "content-type": contentType, "content-length": Buffer.byteLength(body) })
        .end(body);
    });
}
