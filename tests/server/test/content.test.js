import assert from "node:assert/strict";
import http from "node:http";
import { brotliDecompressSync, gunzipSync, inflateSync } from "node:zlib";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer();
const UTF8 = JSON.stringify({ encoding: "test", ok: true, items: [1, 2, 3] });

function raw(path) {
  return new Promise((resolve, reject) => {
    const request = http.get(t.url + path, (response) => {
      const chunks = [];
      response.on("data", (chunk) => chunks.push(chunk));
      response.on("end", () => resolve({ headers: response.headers, body: Buffer.concat(chunks) }));
    });
    request.on("error", reject);
  });
}

describe("contenus encodés (plan 17)", () => {
  it("/gzip, /deflate et /brotli sont réellement compressés et se décodent en JSON", async () => {
    const cases = [
      ["/gzip", "gzip", gunzipSync],
      ["/deflate", "deflate", inflateSync],
      ["/brotli", "br", brotliDecompressSync],
    ];
    for (const [path, encoding, decode] of cases) {
      const { headers, body } = await raw(path);
      assert.equal(headers["content-encoding"], encoding);
      assert.equal(Number(headers["content-length"]), body.length);
      assert.equal(Number(headers["x-uncompressed-size"]), Buffer.byteLength(UTF8));
      assert.equal(decode(body).toString("utf8"), UTF8);
    }
  });

  it("/html contient un script, /xml, /image/png et /pdf ont le bon type", async () => {
    const html = await t.fetch("/html");
    assert.match(html.headers.get("content-type"), /^text\/html/);
    const source = await html.text();
    assert.match(source, /<script>window\.__TAURI__/);
    assert.match((await t.fetch("/xml")).headers.get("content-type"), /xml/);
    const png = await t.fetch("/image/png");
    assert.equal(png.headers.get("content-type"), "image/png");
    assert.deepEqual(
      [...new Uint8Array(await png.arrayBuffer()).slice(0, 4)],
      [0x89, 0x50, 0x4e, 0x47],
    );
    const pdf = await t.fetch("/pdf");
    assert.equal(pdf.headers.get("content-type"), "application/pdf");
    assert.match(await pdf.text(), /^%PDF-/);
  });

  it("/json/large?items=10 est un tableau de 10 objets", async () => {
    const response = await t.fetch("/json/large?items=10");
    const data = await response.json();
    assert.equal(data.length, 10);
    assert.equal(data[0].id, 1);
    assert.equal(data[0].name, "Item 1");
    assert.equal(typeof data[0].value, "number");
    assert.ok(Array.isArray(data[0].tags));
  });

  it("sert les formats texte, l'image SVG et le fichier à enregistrer", async () => {
    const types = {
      "/csv": "text/csv",
      "/yaml": "application/yaml",
      "/ndjson": "application/x-ndjson",
      "/image/svg": "image/svg+xml",
      "/html/table": "text/html",
      "/download": "text/csv",
    };
    for (const [path, type] of Object.entries(types)) {
      const res = await t.fetch(path);
      assert.equal(res.headers.get("content-type").split(";")[0], type);
      assert.ok((await res.text()).length > 0);
    }
    const file = await t.fetch("/download");
    assert.match(file.headers.get("content-disposition"), /^attachment; filename="catalogue-ete/);
    const latin1 = Buffer.from(await (await t.fetch("/latin1")).arrayBuffer());
    assert.equal(latin1.toString("latin1"), "Déjà vu, été, façade\n");
  });

  it("décrit un envoi et répond 304 à l'ETag connu", async () => {
    const body = new FormData();
    body.set("titre", "photo");
    body.set("fichier", new Blob(["abc"]), "a.txt");
    const sent = await t.json("/upload", { method: "POST", body });
    assert.deepEqual(
      sent.body.fields.map(({ name, size, filename }) => [name, size, filename]),
      [
        ["titre", 5, undefined],
        ["fichier", 3, "a.txt"],
      ],
    );
    assert.equal((await t.fetch("/upload", { method: "POST" })).status, 400);
    const first = await t.fetch("/etag/v1");
    const etag = first.headers.get("etag");
    assert.equal((await t.fetch("/etag/v1", { headers: { "if-none-match": etag } })).status, 304);
  });
});
