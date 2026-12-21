import { product, userOf } from "./auth.js";
import { sendJson } from "../http.js";

function denied(ctx) {
  sendJson(
    ctx.res,
    401,
    { code: "unauthorized", message: "Authentification requise" },
    { "WWW-Authenticate": 'Bearer realm="u-fetch"' },
  );
}

function invalid(ctx, details) {
  sendJson(ctx.res, 422, {
    error: { code: "validation-failed", message: "Produit invalide" },
    details,
  });
}

function readBody(ctx) {
  try {
    const value = JSON.parse(ctx.body.toString("utf8") || "{}");
    if (value === null || typeof value !== "object" || Array.isArray(value)) {
      return { errors: [{ field: "body", message: "objet JSON attendu" }] };
    }
    return { value };
  } catch {
    return { errors: [{ field: "body", message: "JSON invalide" }] };
  }
}

function validate(input, partial) {
  const errors = [];
  const has = (key) => Object.prototype.hasOwnProperty.call(input, key);
  if (!partial || has("name")) {
    if (typeof input.name !== "string" || input.name.trim() === "") {
      errors.push({ field: "name", message: "chaîne non vide attendue" });
    }
  }
  if (!partial || has("price")) {
    if (typeof input.price !== "number" || !Number.isFinite(input.price) || input.price < 0) {
      errors.push({ field: "price", message: "nombre positif attendu" });
    }
  }
  if (has("stock") && (!Number.isInteger(input.stock) || input.stock < 0)) {
    errors.push({ field: "stock", message: "entier positif attendu" });
  }
  if (has("category") && typeof input.category !== "string") {
    errors.push({ field: "category", message: "chaîne attendue" });
  }
  return errors;
}

function idOf(ctx) {
  const id = Number(ctx.params.id);
  return Number.isInteger(id) && id > 0 ? id : undefined;
}

function current(ctx, id) {
  if (ctx.state.deletedProducts.has(id)) return undefined;
  if (ctx.state.products.has(id)) return ctx.state.products.get(id);
  return id <= ctx.state.config.productCount ? product(id) : undefined;
}

/** CRUD `/products/:id` (plan 26) : le catalogue du plan 33 réutilise ces formes. */
export function productsRoutes(router) {
  router
    .add("GET", "/products/:id", "Produit par identifiant (Bearer requis)", (ctx) => {
      if (!userOf(ctx)) return denied(ctx);
      const id = idOf(ctx);
      const found = id === undefined ? undefined : current(ctx, id);
      if (!found) return sendJson(ctx.res, 404, { code: "product-not-found", id: ctx.params.id });
      sendJson(ctx.res, 200, found);
    })
    .add("POST", "/products", "Crée un produit (422 avec détails si invalide)", (ctx) => {
      if (!userOf(ctx)) return denied(ctx);
      const parsed = readBody(ctx);
      if (parsed.errors) return invalid(ctx, parsed.errors);
      const errors = validate(parsed.value, false);
      if (errors.length) return invalid(ctx, errors);
      const id = ctx.state.nextProductId++;
      const created = {
        ...product(id),
        ...parsed.value,
        id,
        sku: `SKU-${String(id).padStart(6, "0")}`,
        stock: parsed.value.stock ?? 0,
        category: parsed.value.category ?? "Custom",
        createdAt: new Date().toISOString(),
      };
      ctx.state.products.set(id, created);
      sendJson(ctx.res, 201, created, { location: `/products/${id}` });
    })
    .add("PUT", "/products/:id", "Remplace un produit", (ctx) => {
      if (!userOf(ctx)) return denied(ctx);
      const id = idOf(ctx);
      const before = id === undefined ? undefined : current(ctx, id);
      if (!before || id === undefined) return sendJson(ctx.res, 404, { code: "product-not-found" });
      const parsed = readBody(ctx);
      if (parsed.errors) return invalid(ctx, parsed.errors);
      const errors = validate(parsed.value, false);
      if (errors.length) return invalid(ctx, errors);
      const replaced = {
        ...before,
        ...parsed.value,
        id,
        sku: before.sku ?? `SKU-${String(id).padStart(6, "0")}`,
        createdAt: before.createdAt ?? new Date().toISOString(),
        stock: parsed.value.stock ?? 0,
        category: parsed.value.category ?? before.category ?? "Custom",
      };
      ctx.state.products.set(id, replaced);
      sendJson(ctx.res, 200, replaced);
    })
    .add("PATCH", "/products/:id", "Modifie partiellement un produit", (ctx) => {
      if (!userOf(ctx)) return denied(ctx);
      const id = idOf(ctx);
      const before = id === undefined ? undefined : current(ctx, id);
      if (!before || id === undefined) return sendJson(ctx.res, 404, { code: "product-not-found" });
      const parsed = readBody(ctx);
      if (parsed.errors) return invalid(ctx, parsed.errors);
      const errors = validate(parsed.value, true);
      if (errors.length) return invalid(ctx, errors);
      const patched = { ...before, ...parsed.value, id };
      ctx.state.products.set(id, patched);
      sendJson(ctx.res, 200, patched);
    })
    .add("DELETE", "/products/:id", "Supprime un produit", (ctx) => {
      if (!userOf(ctx)) return denied(ctx);
      const id = idOf(ctx);
      const found = id === undefined ? undefined : current(ctx, id);
      if (!found || id === undefined) return sendJson(ctx.res, 404, { code: "product-not-found" });
      ctx.state.deletedProducts.add(id);
      ctx.state.products.delete(id);
      ctx.res.writeHead(204).end();
    });
}
