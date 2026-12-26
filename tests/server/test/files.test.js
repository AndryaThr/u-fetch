import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";
import { piece } from "../src/routes/files.js";

const t = useServer();
const bytes = async (response) => Buffer.from(await response.arrayBuffer());

describe("fichiers de taille choisie (plan 82)", () => {
  it("envoie la taille demandée, avec ou sans Content-Length", async () => {
    const known = await t.fetch("/file/200000?name=a.bin");
    assert.equal(known.headers.get("content-length"), "200000");
    assert.match(known.headers.get("content-disposition"), /a\.bin/);
    assert.deepEqual(await bytes(known), piece(0, 200000));
    const unknown = await t.fetch("/file/200000?length=0");
    assert.equal(unknown.headers.get("content-length"), null);
    assert.equal((await bytes(unknown)).length, 200000);
  });

  it("coupe en route, puis rend la suite à qui la demande", async () => {
    const cut = await t.fetch("/file/200000?cut=70000");
    await assert.rejects(bytes(cut));
    const headers = { range: "bytes=70000-", "if-range": cut.headers.get("etag") };
    const next = await t.fetch("/file/200000?cut=70000", { headers });
    assert.equal(next.status, 206);
    assert.equal(next.headers.get("content-range"), "bytes 70000-199999/200000");
    assert.deepEqual(await bytes(next), piece(70000, 200000));
    const changed = await t.fetch("/file/9", { headers: { ...headers, "if-range": '"x"' } });
    assert.equal(changed.status, 200);
    const refused = await t.fetch("/file/9?ranges=0", { headers: { range: "bytes=2-" } });
    assert.equal(refused.status, 200);
  });

  it("/endless écrit jusqu'à ce qu'on raccroche", async () => {
    const stop = new AbortController();
    const response = await t.fetch("/endless?every=10", { signal: stop.signal });
    const reader = response.body.getReader();
    let text = "";
    while (!text.includes("ligne 3")) text += Buffer.from((await reader.read()).value).toString();
    stop.abort();
    await assert.rejects(reader.read());
  });
});
