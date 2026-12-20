import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();
const md5 = (text) => createHash("md5").update(text).digest("hex");

const login = async (username = "demo", password = "demo") =>
  t.json("/auth/login", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ username, password }),
  });

describe("/auth/login et /auth/me", () => {
  it("demo/demo renvoie un jeton et pose le cookie session", async () => {
    const { status, body, headers } = await login();
    assert.equal(status, 200);
    assert.equal(typeof body.token, "string");
    assert.equal(body.username, "demo");
    assert.match(headers.get("set-cookie"), /^session=/);
    const me = await t.json("/auth/me", { headers: { authorization: `Bearer ${body.token}` } });
    assert.equal(me.status, 200);
    assert.equal(me.body.username, "demo");
    const cookie = headers.get("set-cookie").split(";")[0];
    const byCookie = await t.json("/auth/me", { headers: { cookie } });
    assert.equal(byCookie.status, 200);
    assert.equal(byCookie.body.username, "demo");
  });

  it("mauvais identifiants ou corps invalide", async () => {
    assert.equal((await login("demo", "faux")).status, 401);
    assert.equal((await login("ada", "lovelace")).status, 200);
    const invalid = await t.fetch("/auth/login", { method: "POST", body: "{pas du json" });
    assert.equal(invalid.status, 400);
    assert.equal((await t.fetch("/auth/me")).status, 401);
    assert.equal(
      (await t.fetch("/auth/me", { headers: { authorization: "Bearer inconnu" } })).status,
      401,
    );
  });
});

describe("/products", () => {
  it("401 sans jeton, 200 et pagination avec un jeton de login", async () => {
    assert.equal((await t.fetch("/products")).status, 401);
    const { body: auth } = await login();
    const { status, body } = await t.json("/products?page=2&size=5", {
      headers: { authorization: `Bearer ${auth.token}` },
    });
    assert.equal(status, 200);
    assert.equal(body.total, 1234);
    assert.equal(body.page, 2);
    assert.equal(body.size, 5);
    assert.equal(body.totalPages, Math.ceil(1234 / 5));
    assert.equal(body.items.length, 5);
    assert.equal(body.items[0].id, 6);
    assert.deepEqual(Object.keys(body.items[0]).sort(), [
      "category",
      "createdAt",
      "id",
      "name",
      "price",
      "sku",
      "stock",
    ]);
    assert.equal((await t.fetch("/products?page=0")).status, 401);
  });

  it("accepte test-token et le cookie session", async () => {
    assert.equal(
      (await t.fetch("/products?size=2", { headers: { authorization: "Bearer test-token" } }))
        .status,
      200,
    );
    const { headers } = await login();
    const cookie = headers.get("set-cookie").split(";")[0];
    assert.equal((await t.fetch("/products?size=1", { headers: { cookie } })).status, 200);
  });
});

describe("authentifications de base", () => {
  it("Basic : bon mot de passe 200, mauvais 401", async () => {
    const good = Buffer.from("demo:demo").toString("base64");
    assert.equal(
      (await t.fetch("/basic-auth/demo/demo", { headers: { authorization: `Basic ${good}` } }))
        .status,
      200,
    );
    const bad = await t.fetch("/basic-auth/demo/demo", {
      headers: { authorization: `Basic ${Buffer.from("demo:faux").toString("base64")}` },
    });
    assert.equal(bad.status, 401);
    assert.match(bad.headers.get("www-authenticate"), /^Basic/);
    assert.equal((await t.fetch("/basic-auth/demo/demo")).status, 401);
  });

  it("Bearer : test-token ou jeton de login seulement", async () => {
    assert.equal(
      (await t.fetch("/bearer", { headers: { authorization: "Bearer test-token" } })).status,
      200,
    );
    const { body: auth } = await login();
    assert.equal(
      (await t.fetch("/bearer", { headers: { authorization: `Bearer ${auth.token}` } })).status,
      200,
    );
    const bad = await t.fetch("/bearer", { headers: { authorization: "Bearer faux" } });
    assert.equal(bad.status, 401);
    assert.match(bad.headers.get("www-authenticate"), /^Bearer/);
  });

  it("API key : en-tête X-Api-Key ou query api_key", async () => {
    assert.equal(
      (await t.fetch("/api-key", { headers: { "x-api-key": "test-api-key" } })).status,
      200,
    );
    assert.equal((await t.fetch("/api-key?api_key=test-api-key")).status, 200);
    assert.equal((await t.fetch("/api-key", { headers: { "x-api-key": "fausse" } })).status, 401);
    assert.equal((await t.fetch("/api-key")).status, 401);
  });

  it("Digest : challenge, réponse qop auth MD5, mauvaise réponse 401", async () => {
    const first = await t.fetch("/digest-auth/demo/demo");
    assert.equal(first.status, 401);
    const challenge = first.headers.get("www-authenticate");
    assert.match(challenge, /^Digest /);
    const field = (name) => new RegExp(`${name}="([^"]+)"`).exec(challenge)?.[1];
    const realm = field("realm");
    const nonce = field("nonce");
    assert.ok(realm && nonce);
    const uri = "/digest-auth/demo/demo";
    const nc = "00000001";
    const cnonce = "0a4f113b";
    const ha1 = md5(`demo:${realm}:demo`);
    const ha2 = md5(`GET:${uri}`);
    const response = md5(`${ha1}:${nonce}:${nc}:${cnonce}:auth:${ha2}`);
    const authorization =
      `Digest username="demo", realm="${realm}", nonce="${nonce}", uri="${uri}", ` +
      `qop=auth, nc=${nc}, cnonce="${cnonce}", response="${response}", algorithm=MD5`;
    const ok = await t.fetch(uri, { headers: { authorization } });
    assert.equal(ok.status, 200);
    assert.equal((await ok.json()).authenticated, true);
    const wrong = await t.fetch(uri, {
      headers: {
        authorization: authorization.replace(/response="[0-9a-f]+"/, 'response="00000000"'),
      },
    });
    assert.equal(wrong.status, 401);
    assert.equal((await t.fetch("/digest-auth/demo/faux")).status, 401);
  });
});
