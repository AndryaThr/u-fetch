import { sendJson } from "../http.js";

const json = (schema, example) => ({
  content: { "application/json": { schema, ...(example === undefined ? {} : { example }) } },
});
const ok = (description = "OK") => ({ 200: { description, ...json({ type: "object" }) } });
const path = (name, example, type = "integer") => ({
  name,
  in: "path",
  required: true,
  schema: { type, example },
});

/**
 * Spécification OpenAPI 3.1 des routes publiques du backend (plan 22), écrite à
 * la main : chaque opération a des exemples qui la font passer telle quelle.
 * Le serveur est l'origine de la requête (port de test variable).
 */
export function openapiSpec(origin) {
  return {
    openapi: "3.1.0",
    info: {
      title: "u-fetch test backend",
      version: "1.0.0",
      description: "Routes déterministes du backend de test.",
    },
    servers: [{ url: origin }],
    tags: [
      { name: "basics", description: "Echo, statuts, délais" },
      { name: "http", description: "Méthodes, headers, redirections" },
      { name: "content", description: "Types de contenu" },
      { name: "auth", description: "Connexion" },
      { name: "contracts", description: "Routes /v2 : écarts volontaires au contrat" },
    ],
    paths: {
      "/health": {
        get: { tags: ["basics"], summary: "Health", operationId: "healthCheck", responses: ok() },
      },
      "/anything": {
        post: {
          tags: ["basics"],
          summary: "Echo JSON",
          requestBody: json({ $ref: "#/components/schemas/Item" }),
          responses: ok(),
        },
        put: {
          tags: ["basics"],
          summary: "Echo urlencoded",
          requestBody: {
            content: {
              "application/x-www-form-urlencoded": {
                schema: {
                  type: "object",
                  properties: {
                    name: { type: "string", example: "Ada" },
                    age: { type: "integer" },
                  },
                },
              },
            },
          },
          responses: ok(),
        },
        patch: {
          tags: ["basics"],
          summary: "Echo multipart",
          requestBody: {
            content: {
              "multipart/form-data": {
                schema: { type: "object", properties: { label: { type: "string", example: "x" } } },
              },
            },
          },
          responses: ok(),
        },
      },
      "/anything/{rest}": {
        get: {
          tags: ["basics"],
          summary: "Echo sub-path",
          parameters: [
            path("rest", "a-b", "string"),
            { name: "q", in: "query", required: true, schema: { type: "string", example: "é x" } },
            { name: "X-Trace", in: "header", schema: { type: "string", example: "t1" } },
          ],
          responses: ok(),
        },
      },
      "/status/{code}": {
        get: {
          tags: ["basics"],
          summary: "Status",
          parameters: [path("code", 201)],
          responses: { 201: { description: "Created" } },
        },
      },
      "/delay/{ms}": {
        get: { tags: ["basics"], summary: "Delay", parameters: [path("ms", 5)], responses: ok() },
      },
      "/bytes/{n}": {
        get: {
          tags: ["basics"],
          summary: "Bytes",
          parameters: [path("n", 16)],
          responses: { 200: { description: "Bytes", content: { "application/octet-stream": {} } } },
        },
      },
      "/json/large": {
        get: {
          tags: ["basics"],
          summary: "Large JSON",
          parameters: [
            { name: "items", in: "query", required: true, schema: { type: "integer", example: 3 } },
          ],
          responses: ok(),
        },
      },
      "/get": { get: { tags: ["http"], summary: "GET only", responses: ok() } },
      "/delete": { delete: { tags: ["http"], summary: "DELETE only", responses: ok() } },
      "/headers": {
        get: {
          tags: ["http"],
          summary: "Headers",
          parameters: [{ name: "X-Demo", in: "header", schema: { type: "string", example: "1" } }],
          responses: ok(),
        },
      },
      "/redirect/{n}": {
        get: { tags: ["http"], summary: "Redirects", parameters: [path("n", 1)], responses: ok() },
      },
      "/xml": { get: { tags: ["content"], summary: "XML", responses: ok() } },
      "/html": { get: { tags: ["content"], summary: "HTML", responses: ok() } },
      "/gzip": { get: { tags: ["content"], summary: "Gzip", responses: ok() } },
      "/auth/login": {
        post: {
          tags: ["auth"],
          summary: "Login",
          requestBody: json(
            {
              type: "object",
              properties: { username: { type: "string" }, password: { type: "string" } },
            },
            { username: "demo", password: "demo" },
          ),
          responses: ok("Token"),
        },
      },
      "/graphql": {
        post: {
          summary: "GraphQL",
          requestBody: json({ type: "object" }, { query: "{ categories }" }),
          responses: ok(),
        },
      },
      "/v2/missing": {
        get: {
          tags: ["contracts"],
          summary: "Contrat : champ manquant",
          operationId: "contractMissing",
          responses: {
            200: {
              description: "OK",
              ...json({
                type: "object",
                required: ["id", "name"],
                properties: { id: { type: "integer" }, name: { type: "string" } },
              }),
            },
          },
        },
      },
      "/v2/type": {
        get: {
          tags: ["contracts"],
          summary: "Contrat : type différent",
          operationId: "contractType",
          responses: {
            200: {
              description: "OK",
              ...json({
                type: "object",
                required: ["id"],
                properties: { id: { type: "integer" } },
              }),
            },
          },
        },
      },
      "/v2/status": {
        get: {
          tags: ["contracts"],
          summary: "Contrat : statut non documenté",
          operationId: "contractStatus",
          responses: { 200: { description: "OK" } },
        },
      },
      "/v2/extra": {
        get: {
          tags: ["contracts"],
          summary: "Contrat : propriété en trop",
          operationId: "contractExtra",
          responses: {
            200: {
              description: "OK",
              ...json({
                type: "object",
                required: ["id"],
                additionalProperties: false,
                properties: { id: { type: "integer" } },
              }),
            },
          },
        },
      },
    },
    components: {
      schemas: {
        Item: {
          type: "object",
          properties: {
            id: { type: "integer", readOnly: true },
            name: { type: "string", example: "Lamp" },
            tags: { type: "array", items: { type: "string", example: "a" } },
          },
        },
      },
    },
  };
}

/** Spécification avec les retouches de `PATCH /__admin/openapi`. */
function edited(spec, edits) {
  for (const [route, operation] of edits) {
    const [method, path] = route.split(" ");
    if (operation) (spec.paths[path] ??= {})[method] = operation;
    else {
      delete spec.paths[path]?.[method];
      if (spec.paths[path] && Object.keys(spec.paths[path]).length === 0) delete spec.paths[path];
    }
  }
  return spec;
}

export function openapiRoutes(router, state) {
  router.add("GET", "/openapi.json", "Spécification OpenAPI 3.1 du backend", (ctx) => {
    const host = ctx.req.headers.host ?? ctx.req.headers[":authority"] ?? "127.0.0.1";
    const scheme = ctx.req.socket?.encrypted ? "https" : "http";
    sendJson(ctx.res, 200, edited(openapiSpec(`${scheme}://${host}`), state.openapi));
  });
}
