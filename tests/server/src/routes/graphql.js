import { createHash } from "node:crypto";
import { describeContent } from "../content.js";
import { sendJson, sleep } from "../http.js";

const CATEGORIES = ["BOOKS", "TOOLS", "CLOTHING"];
const PRODUCTS = Array.from({ length: 30 }, (_, index) => ({
  id: `p${index + 1}`,
  name: `Produit ${index + 1}`,
  price: 10 + index,
  category: CATEGORIES[index % CATEGORIES.length],
  oldPrice: 12 + index,
}));

function graphqlError(message, line = 1, column = 1, path = []) {
  return { message, locations: [{ line, column }], path };
}

function connection(variables) {
  const first = Math.max(0, Math.min(Number(variables.first ?? 3), 100));
  const start = Number(String(variables.after ?? "").replace("cursor:", "") || 0);
  const nodes = PRODUCTS.slice(start, start + first);
  return {
    products: {
      edges: nodes.map((node) => ({ node })),
      pageInfo: {
        hasNextPage: start + first < PRODUCTS.length,
        endCursor: `cursor:${start + first}`,
      },
    },
  };
}

/** SDL du catalogue : la référence des tests d'autocomplétion et de validation. */
export const SCHEMA_SDL = `enum Category { BOOKS TOOLS CLOTHING }
type Product { id: ID! name: String! price: Float! category: Category! oldPrice: Float @deprecated(reason: "Utiliser price") }
type ProductEdge { node: Product! cursor: String }
type PageInfo { hasNextPage: Boolean! endCursor: String }
type ProductConnection { edges: [ProductEdge!]! pageInfo: PageInfo! }
type Item { id: ID! }
input ProductInput { name: String! price: Float! category: Category! }
type Query { products(first: Int = 3, after: String): ProductConnection! categories: [Category!]! flaky: [Item] }
type Mutation { createProduct(input: ProductInput!): Product! uploadPhoto(file: Upload!, note: String): Photo! }
type Photo { name: String! size: Int! type: String! note: String }
type Tick { n: Int! at: Float! }
type Subscription { ticks(count: Int = 3, interval: Int = 10): Tick! }
scalar Upload
`;

/** Schéma v2 (plan 54) : ancien champ retiré, enum enrichi, argument requis ajouté. */
export const SCHEMA_V2_SDL = `enum Category { BOOKS TOOLS CLOTHING ELECTRONICS }
type Product { id: ID! name: String! price: Float! category: Category! rating: Float }
type ProductEdge { node: Product! cursor: String }
type PageInfo { hasNextPage: Boolean! endCursor: String }
type ProductConnection { edges: [ProductEdge!]! pageInfo: PageInfo! }
type Item { id: ID! }
input ProductInput { name: String! price: Float! category: Category! }
type Query { products(first: Int = 5, after: String): ProductConnection! categories(includeHidden: Boolean!): [Category!]! flaky: [Item] }
type Mutation { createProduct(input: ProductInput!): Product! uploadPhoto(file: Upload!, note: String): Photo! }
type Photo { name: String! size: Int! type: String! note: String }
type Tick { n: Int! at: Float! }
type Subscription { ticks(count: Int = 3, interval: Int = 10): Tick! }
scalar Upload
`;

// Référence de type `[Product!]!` → forme d'introspection.
function typeRef(text, sdl = SCHEMA_SDL) {
  if (text.endsWith("!"))
    return { kind: "NON_NULL", name: null, ofType: typeRef(text.slice(0, -1), sdl) };
  if (text.startsWith("["))
    return { kind: "LIST", name: null, ofType: typeRef(text.slice(1, -1), sdl) };
  const kinds = {
    ID: "SCALAR",
    String: "SCALAR",
    Int: "SCALAR",
    Float: "SCALAR",
    Boolean: "SCALAR",
    Upload: "SCALAR",
  };
  const kind =
    kinds[text] ??
    (/^enum /m.test(sdl) && new RegExp(`^enum ${text} `, "m").test(sdl)
      ? "ENUM"
      : new RegExp(`^input ${text} `, "m").test(sdl)
        ? "INPUT_OBJECT"
        : "OBJECT");
  return { kind, name: text, ofType: null };
}

function inputValue(text, sdl = SCHEMA_SDL) {
  const [, name, type, def] = /^(\w+):\s*([^=]+?)\s*(?:=\s*(.+))?$/.exec(text.trim());
  return { name, description: null, type: typeRef(type, sdl), defaultValue: def ?? null };
}

// Champs d'un bloc `{ … }` : `nom(args): Type @deprecated(reason: "…")`.
function fields(body, sdl = SCHEMA_SDL) {
  const re = /(\w+)(?:\(([^)]*)\))?:\s*([\w[\]!]+)(\s*@deprecated\(reason: "([^"]*)"\))?/g;
  return [...body.matchAll(re)].map(([, name, args, type, deprecated, reason]) => ({
    name,
    description: null,
    args: args ? args.split(",").map((arg) => inputValue(arg, sdl)) : [],
    type: typeRef(type, sdl),
    isDeprecated: Boolean(deprecated),
    deprecationReason: reason ?? null,
  }));
}

function introspection(sdl = SCHEMA_SDL) {
  const types = [];
  for (const [, keyword, name, body] of sdl.matchAll(
    /^(enum|type|input) (\w+) \{(.*)\}$/gm,
  )) {
    const base = {
      kind: "OBJECT",
      name,
      description: null,
      fields: null,
      inputFields: null,
      interfaces: null,
      enumValues: null,
      possibleTypes: null,
    };
    if (keyword === "enum") {
      types.push({
        ...base,
        kind: "ENUM",
        enumValues: body
          .trim()
          .split(/\s+/)
          .map((value) => ({
            name: value,
            description: null,
            isDeprecated: false,
            deprecationReason: null,
          })),
      });
    } else if (keyword === "input") {
      types.push({
        ...base,
        kind: "INPUT_OBJECT",
        inputFields: body
          .split(/\s(?=\w+:)/)
          .filter((p) => p.trim())
          .map((field) => inputValue(field, sdl)),
      });
    } else {
      types.push({ ...base, fields: fields(body, sdl), interfaces: [] });
    }
  }
  for (const name of ["ID", "String", "Int", "Float", "Boolean", "Upload"]) {
    types.push({ kind: "SCALAR", name, description: null });
  }
  return {
    __schema: {
      queryType: { name: "Query" },
      mutationType: { name: "Mutation" },
      subscriptionType: { name: "Subscription" },
      types,
      directives: [],
    },
  };
}

/** Argument écrit dans la requête (`count: 3`, `count: $n`) ou valeur par défaut. */
function argument(query, variables, name, fallback) {
  const [, raw] = new RegExp(`\\b${name}:\\s*(\\$?\\w+)`).exec(query) ?? [];
  const value = raw?.startsWith("$") ? variables[raw.slice(1)] : raw;
  return value === undefined ? fallback : Number(value);
}

/** Résultats de `subscription { ticks(count, interval) { n at } }`, ou une erreur. */
export async function* subscribe({ query = "", variables }) {
  const args = variables ?? {};
  if (!/\bticks\b/.test(query)) {
    // Une requête simple passe aussi par une subscription.
    yield execute(query, args);
    return;
  }
  const count = argument(query, args, "count", 3);
  const interval = argument(query, args, "interval", 10);
  for (let n = 1; n <= count; n++) {
    yield { data: { ticks: { n, at: Date.now() } } };
    if (interval > 0) await sleep(interval);
    else if (n % 500 === 0) await sleep(0);
  }
}

function uploadPhoto(variables) {
  const { file, note = null } = variables;
  if (!file?.name) return { errors: [graphqlError("Fichier manquant", 1, 1, ["uploadPhoto"])] };
  return { data: { uploadPhoto: { ...file, note } } };
}

function execute(query, variables, sdl = SCHEMA_SDL) {
  if (/uploadPhoto/.test(query)) return uploadPhoto(variables);
  if (/__schema|__type/.test(query)) return { data: introspection(sdl) };
  if (/flaky/.test(query)) {
    return {
      data: { flaky: [{ id: "1" }, null] },
      errors: [graphqlError("Champ instable", 3, 5, ["flaky", 1])],
    };
  }
  if (/createProduct/.test(query)) {
    const input = variables.input ?? {};
    if (!input.name || typeof input.price !== "number" || !CATEGORIES.includes(input.category)) {
      return { errors: [graphqlError("Variable input invalide", 1, 1, ["createProduct"])] };
    }
    const product = {
      id: `p${PRODUCTS.length + 1}`,
      name: input.name,
      price: input.price,
      category: input.category,
      oldPrice: input.price,
    };
    PRODUCTS.push(product);
    return { data: { createProduct: product } };
  }
  if (/categories/.test(query)) return { data: { categories: CATEGORIES } };
  if (/products/.test(query)) {
    const result = connection(variables);
    if (/oldPrice/.test(query)) {
      return {
        data: {
          ...result,
          _deprecated: "oldPrice est déprécié",
        },
      };
    }
    return { data: result };
  }
  return { errors: [graphqlError("Validation error: champ inconnu")] };
}

/** Requêtes persistées connues : empreinte → texte. */
const PERSISTED = new Map();

/** Une opération : requête persistée, introspection protégée, exécution. */
function sdlFor(ctx) {
  return ctx.url.pathname === "/graphql/v2" ? SCHEMA_V2_SDL : SCHEMA_SDL;
}

function run(ctx, payload, sdl = SCHEMA_SDL) {
  let query = payload.query ?? "";
  const hash = payload.extensions?.persistedQuery?.sha256Hash;
  if (hash && !query) {
    query = PERSISTED.get(hash) ?? "";
    if (!query) {
      const error = {
        message: "PersistedQueryNotFound",
        extensions: { code: "PERSISTED_QUERY_NOT_FOUND" },
      };
      return { status: 200, body: { errors: [error] } };
    }
  } else if (hash) {
    if (createHash("sha256").update(query).digest("hex") !== hash) {
      return { status: 400, body: { errors: [graphqlError("provided sha does not match query")] } };
    }
    PERSISTED.set(hash, query);
  }
  if (!query) return { status: 400, body: { errors: [graphqlError("query manquante")] } };
  if (
    /__schema|__type\b/.test(query) &&
    ctx.req.headers.authorization !== "Bearer test-graphql-admin"
  ) {
    return { status: 401, body: { errors: [graphqlError("Introspection protégée par Bearer")] } };
  }
  return { status: 200, body: execute(query, payload.variables ?? {}, sdl) };
}

/** Multipart request spec : `operations`, `map` et fichiers, remis dans les variables. */
function multipart(ctx) {
  const { fields } = describeContent(ctx.req.headers["content-type"], ctx.body);
  const part = (name) => fields.find((field) => field.name === name);
  const operations = JSON.parse(part("operations").value);
  const map = JSON.parse(part("map").value);
  for (const [name, paths] of Object.entries(map)) {
    const { filename, contentType, size } = part(name);
    for (const path of paths) {
      const steps = path.split(".");
      const last = steps.pop();
      const target = steps.reduce((at, step) => at[step], operations);
      if (target[last] !== null) throw new Error(`${path} doit valoir null`);
      target[last] = { name: filename, type: contentType, size };
    }
  }
  return operations;
}

/** `@defer` / `@stream` : trois parties `multipart/mixed` ; ?spec=2023 : forme `pending`/`id`. */
async function incremental(ctx) {
  const modern = ctx.url.searchParams.get("spec") === "2023";
  const [p1, p2, p3] = PRODUCTS;
  const parts = modern
    ? [
        {
          data: { product: { id: p1.id }, products: [p1.name] },
          pending: [
            { id: "0", path: ["product"], label: "détails" },
            { id: "1", path: ["products"] },
          ],
          hasNext: true,
        },
        {
          incremental: [
            { id: "0", data: { name: p1.name, price: p1.price } },
            { id: "1", items: [p2.name] },
          ],
          completed: [{ id: "0" }],
          hasNext: true,
        },
        { incremental: [{ id: "1", items: [p3.name] }], completed: [{ id: "1" }], hasNext: false },
      ]
    : [
        { data: { product: { id: p1.id }, products: [p1.name] }, hasNext: true },
        {
          incremental: [
            { path: ["product"], label: "détails", data: { name: p1.name, price: p1.price } },
            { path: ["products", 1], items: [p2.name] },
          ],
          hasNext: true,
        },
        { incremental: [{ path: ["products", 2], items: [p3.name] }], hasNext: false },
      ];
  ctx.res.writeHead(200, { "content-type": 'multipart/mixed; boundary="-"; deferSpec=20220824' });
  ctx.res.write("---");
  for (const [at, part] of parts.entries()) {
    const end = at === parts.length - 1 ? "--\r\n" : "";
    ctx.res.write(
      `\r\nContent-Type: application/json; charset=utf-8\r\n\r\n${JSON.stringify(part)}\r\n---${end}`,
    );
    if (!end) await sleep(40, ctx.signal);
  }
  ctx.res.end();
}

/** graphql-sse, connexions distinctes : `next` par résultat, puis `complete`. */
async function overSse(ctx, payload) {
  ctx.res.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-store" });
  for await (const result of subscribe(payload)) {
    if (ctx.res.destroyed) return;
    ctx.res.write(`event: next\ndata: ${JSON.stringify(result)}\n\n`);
  }
  ctx.res.end("event: complete\ndata:\n\n");
}

/**
 * Subscriptions sur WebSocket : `graphql-transport-ws` et l'ancien `graphql-ws`.
 * ?token= : exigé dans `connection_init` ; ?silent=1 : ne répond jamais `connection_ack`.
 */
export function graphqlSocket(socket, { url }) {
  const legacy = socket.protocol === "graphql-ws";
  const say = (message) =>
    socket.readyState === socket.OPEN && socket.send(JSON.stringify(message));
  const running = new Map();
  let ready = false;
  socket.on("message", async (data) => {
    const { type, id, payload } = JSON.parse(data.toString());
    if (type === "connection_init") {
      const token = url.searchParams.get("token");
      if (token && payload?.token !== token) {
        if (legacy) say({ type: "connection_error", payload: { message: "Forbidden" } });
        return socket.close(4403, "Forbidden");
      }
      if (url.searchParams.has("silent")) return;
      ready = true;
      say({ type: "connection_ack", payload: { session: "g-1" } });
      if (legacy) say({ type: "ka" });
    } else if (type === "connection_terminate") {
      socket.close(1000);
    } else if (type === "complete" || type === "stop") {
      running.delete(id);
    } else if (type === "subscribe" || type === "start") {
      if (!ready) return socket.close(4401, "Unauthorized");
      if (running.has(id)) return socket.close(4409, `Subscriber for ${id} already exists`);
      running.set(id, true);
      if (/\bboom\b/.test(payload.query)) {
        const errors = [graphqlError("Validation error: champ inconnu")];
        running.delete(id);
        return say({ id, type: "error", payload: legacy ? errors[0] : errors });
      }
      for await (const result of subscribe(payload)) {
        if (!running.has(id) || socket.readyState !== socket.OPEN) return;
        say({ id, type: legacy ? "data" : "next", payload: result });
      }
      if (running.delete(id)) say({ id, type: "complete" });
    }
  });
}

/** Faux exécuteur GraphQL du backend de test (plans 20 et 45), sans dépendance. */
export function graphqlRoutes(router) {
  const get = (ctx) => {
    const param = (name) => ctx.url.searchParams.get(name);
    let query = param("query") ?? undefined;
    if (query && param("operationName")) {
      query = query.replace(/^\s*(query|mutation)\s+\w+/, "$1");
    }
    const { status, body } = run(
      ctx,
      {
        query,
        variables: JSON.parse(param("variables") ?? "{}"),
        extensions: JSON.parse(param("extensions") ?? "{}"),
      },
      sdlFor(ctx),
    );
    return sendJson(ctx.res, status, body);
  };
  const handle = (ctx) => {
    let payload;
    try {
      payload = ctx.req.headers["content-type"]?.startsWith("multipart/form-data")
        ? multipart(ctx)
        : JSON.parse(ctx.body.toString("utf8"));
    } catch (error) {
      return sendJson(ctx.res, 400, { errors: [graphqlError(`Body invalide : ${error.message}`)] });
    }
    if (Array.isArray(payload)) {
      return sendJson(
        ctx.res,
        200,
        payload.map((operation) => run(ctx, operation, sdlFor(ctx)).body),
      );
    }
    const accept = ctx.req.headers.accept ?? "";
    if (accept.includes("text/event-stream")) return overSse(ctx, payload);
    if (/@defer|@stream/.test(payload.query ?? "") && accept.includes("multipart/mixed")) {
      return incremental(ctx);
    }
    const { status, body } = run(ctx, payload, sdlFor(ctx));
    return sendJson(
      ctx.res,
      status,
      body,
      status === 401 ? { "www-authenticate": "Bearer" } : undefined,
    );
  };
  router
    .add(
      "POST",
      "/graphql",
      "API GraphQL (produits, catégories, createProduct, uploadPhoto multipart, lots, requêtes persistées, @defer, subscription ticks en SSE ; introspection protégée)",
      handle,
    )
    .add("GET", "/graphql", "API GraphQL via query string", get)
    .add("POST", "/graphql/v2", "API GraphQL v2 : schéma modifié (plan 54)", handle)
    .add("GET", "/graphql/v2", "API GraphQL v2 via query string", get);
}
