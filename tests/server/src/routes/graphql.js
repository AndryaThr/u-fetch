import { sendJson } from "../http.js";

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
type Mutation { createProduct(input: ProductInput!): Product! }
`;

// Référence de type `[Product!]!` → forme d'introspection.
function typeRef(text) {
  if (text.endsWith("!"))
    return { kind: "NON_NULL", name: null, ofType: typeRef(text.slice(0, -1)) };
  if (text.startsWith("[")) return { kind: "LIST", name: null, ofType: typeRef(text.slice(1, -1)) };
  const kinds = {
    ID: "SCALAR",
    String: "SCALAR",
    Int: "SCALAR",
    Float: "SCALAR",
    Boolean: "SCALAR",
  };
  const kind =
    kinds[text] ??
    (/^enum /m.test(SCHEMA_SDL) && new RegExp(`^enum ${text} `, "m").test(SCHEMA_SDL)
      ? "ENUM"
      : new RegExp(`^input ${text} `, "m").test(SCHEMA_SDL)
        ? "INPUT_OBJECT"
        : "OBJECT");
  return { kind, name: text, ofType: null };
}

function inputValue(text) {
  const [, name, type, def] = /^(\w+):\s*([^=]+?)\s*(?:=\s*(.+))?$/.exec(text.trim());
  return { name, description: null, type: typeRef(type), defaultValue: def ?? null };
}

// Champs d'un bloc `{ … }` : `nom(args): Type @deprecated(reason: "…")`.
function fields(body) {
  const re = /(\w+)(?:\(([^)]*)\))?:\s*([\w[\]!]+)(\s*@deprecated\(reason: "([^"]*)"\))?/g;
  return [...body.matchAll(re)].map(([, name, args, type, deprecated, reason]) => ({
    name,
    description: null,
    args: args ? args.split(",").map(inputValue) : [],
    type: typeRef(type),
    isDeprecated: Boolean(deprecated),
    deprecationReason: reason ?? null,
  }));
}

function introspection() {
  const types = [];
  for (const [, keyword, name, body] of SCHEMA_SDL.matchAll(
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
          .map(inputValue),
      });
    } else {
      types.push({ ...base, fields: fields(body), interfaces: [] });
    }
  }
  for (const name of ["ID", "String", "Int", "Float", "Boolean"]) {
    types.push({ kind: "SCALAR", name, description: null });
  }
  return {
    __schema: {
      queryType: { name: "Query" },
      mutationType: { name: "Mutation" },
      subscriptionType: null,
      types,
      directives: [],
    },
  };
}

function execute(query, variables) {
  if (/__schema|__type/.test(query)) return { data: introspection() };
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

/** Faux exécuteur GraphQL du backend de test (plan 20), sans dépendance. */
export function graphqlRoutes(router) {
  const handle = (ctx) => {
    let query = "";
    let variables = {};
    let operationName;
    if (ctx.req.method === "GET") {
      query = ctx.url.searchParams.get("query") ?? "";
      const raw = ctx.url.searchParams.get("variables");
      if (raw) variables = JSON.parse(raw);
      operationName = ctx.url.searchParams.get("operationName") ?? undefined;
      if (operationName) query = query.replace(/^\s*(query|mutation)\s+\w+/, "$1");
    } else {
      let payload;
      try {
        payload = JSON.parse(ctx.body.toString("utf8"));
      } catch {
        return sendJson(ctx.res, 400, { errors: [graphqlError("JSON invalide")] });
      }
      query = payload.query ?? "";
      variables = payload.variables ?? {};
    }
    if (!query) return sendJson(ctx.res, 400, { errors: [graphqlError("query manquante")] });
    if (
      /__schema|__type/.test(query) &&
      ctx.req.headers.authorization !== "Bearer test-graphql-admin"
    ) {
      return sendJson(
        ctx.res,
        401,
        { errors: [graphqlError("Introspection protégée par Bearer")] },
        { "www-authenticate": "Bearer" },
      );
    }
    return sendJson(ctx.res, 200, execute(query, variables));
  };
  router
    .add(
      "POST",
      "/graphql",
      "API GraphQL (produits, catégories, createProduct, introspection protégée)",
      handle,
    )
    .add("GET", "/graphql", "API GraphQL via query string", handle);
}
