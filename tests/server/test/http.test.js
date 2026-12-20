import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();
const sha = (data) => createHash("sha256").update(data).digest("hex");

describe("méthodes", () => {
  for (const method of ["GET", "POST", "PUT", "PATCH", "DELETE"]) {
    it(`/${method.toLowerCase()} accepte ${method} seulement`, async () => {
      const path = `/${method.toLowerCase()}`;
      const { status, body } = await t.json(path, { method });
      assert.equal(status, 200);
      assert.equal(body.method, method);
      const other = method === "GET" ? "POST" : "GET";
      assert.equal((await t.fetch(path, { method: other })).status, 405);
    });
  }

  it("HEAD répond comme GET, sans body", async () => {
    const res = await t.fetch("/get", { method: "HEAD" });
    assert.equal(res.status, 200);
    assert.equal(await res.text(), "");
  });

  it("/headers renvoie les headers reçus", async () => {
    const { body } = await t.json("/headers", { headers: { "x-a": "1" } });
    assert.equal(body.headers["x-a"], "1");
  });
});

describe("echo enrichi", () => {
  it("JSON analysé", async () => {
    const { body } = await t.json("/post", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: '{"a":[1,2]}',
    });
    assert.equal(body.content.kind, "json");
    assert.deepEqual(body.content.json, { a: [1, 2] });
  });

  it("urlencoded : champs dans l'ordre, répétitions comprises", async () => {
    const { body } = await t.json("/post", {
      method: "POST",
      body: new URLSearchParams([
        ["a", "1"],
        ["b", "é &"],
        ["a", "2"],
      ]),
    });
    assert.equal(body.content.kind, "urlencoded");
    assert.deepEqual(body.content.fields, [
      { name: "a", value: "1" },
      { name: "b", value: "é &" },
      { name: "a", value: "2" },
    ]);
  });

  it("multipart : taille et SHA-256 par champ, nom de fichier et type", async () => {
    const file = Buffer.from([0, 1, 2, 255, 254, 13, 10, 45, 45]);
    const form = new FormData();
    form.append("texte", "bonjour");
    form.append("fichier", new Blob([file], { type: "image/png" }), "a.png");
    const { body } = await t.json("/post", { method: "POST", body: form });
    assert.equal(body.content.kind, "multipart");
    const [texte, fichier] = body.content.fields;
    assert.deepEqual(texte, { name: "texte", size: 7, sha256: sha("bonjour"), value: "bonjour" });
    assert.equal(fichier.filename, "a.png");
    assert.equal(fichier.contentType, "image/png");
    assert.equal(fichier.size, file.length);
    assert.equal(fichier.sha256, sha(file));
  });

  it("binaire : taille et SHA-256", async () => {
    const data = Buffer.alloc(300_000, 7);
    const { body } = await t.json("/put", {
      method: "PUT",
      headers: { "content-type": "application/octet-stream" },
      body: data,
    });
    assert.deepEqual(body.content, { kind: "raw", size: data.length, sha256: sha(data) });
  });

  it("sans body : content nul", async () => {
    assert.equal((await t.json("/get")).body.content, null);
  });
});

describe("redirections", () => {
  it("/redirect/:n enchaîne jusqu'à /get", async () => {
    const res = await t.fetch("/redirect/3");
    assert.equal(res.status, 200);
    assert.ok(res.url.endsWith("/get"));
    const first = await t.fetch("/redirect/3", { redirect: "manual" });
    assert.equal(first.status, 302);
    assert.equal(first.headers.get("location"), "/redirect/2");
  });

  it("/redirect-to avec statut", async () => {
    const res = await t.fetch("/redirect-to?url=/get&status=307", { redirect: "manual" });
    assert.equal(res.status, 307);
    assert.equal(res.headers.get("location"), "/get");
    assert.equal((await t.fetch("/redirect-to?url=/get&status=304")).status, 400);
    assert.equal((await t.fetch("/redirect-to")).status, 400);
  });
});

describe("/drip", () => {
  it("envoie le nombre d'octets demandé sur la durée", async () => {
    const start = Date.now();
    const res = await t.fetch("/drip?bytes=50&duration=200");
    const data = Buffer.from(await res.arrayBuffer());
    assert.equal(data.length, 50);
    assert.ok(Date.now() - start >= 150);
  });

  it("paramètres invalides : 400", async () => {
    assert.equal((await t.fetch("/drip?duration=-1")).status, 400);
  });
});

describe("/soap/raw", () => {
  const envelope11 =
    '<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body/></soap:Envelope>';
  const envelope12 =
    '<soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope"><soap:Body/></soap:Envelope>';

  it("SOAP 1.1 : SOAPAction exigé", async () => {
    const res = await t.fetch("/soap/raw", {
      method: "POST",
      headers: { "content-type": "text/xml", soapaction: '"urn:Echo"' },
      body: envelope11,
    });
    assert.equal(res.status, 200);
    assert.match(res.headers.get("content-type"), /^text\/xml/);
    assert.match(await res.text(), /<action>urn:Echo<\/action>/);
    const missing = await t.fetch("/soap/raw", {
      method: "POST",
      headers: { "content-type": "text/xml" },
      body: envelope11,
    });
    assert.equal(missing.status, 400);
  });

  it("SOAP 1.2 : action dans le Content-Type", async () => {
    const res = await t.fetch("/soap/raw", {
      method: "POST",
      headers: { "content-type": 'application/soap+xml; charset=utf-8; action="urn:Echo"' },
      body: envelope12,
    });
    assert.equal(res.status, 200);
    assert.match(await res.text(), /soap-envelope/);
  });

  it("mauvais type ou enveloppe : erreur explicite", async () => {
    const json = await t.fetch("/soap/raw", { method: "POST", body: "{}" });
    assert.equal(json.status, 415);
    const wrong = await t.fetch("/soap/raw", {
      method: "POST",
      headers: { "content-type": "text/xml", soapaction: "urn:Echo" },
      body: envelope12,
    });
    assert.equal(wrong.status, 400);
  });
});
