import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { describe, it } from "node:test";
import { useServer } from "./helpers.js";

const t = useServer({ productCount: 25 });
const NS = {
  1.1: "http://schemas.xmlsoap.org/soap/envelope/",
  1.2: "http://www.w3.org/2003/05/soap-envelope",
};
async function call(body, { version = "1.1", header = "", query = "" } = {}) {
  const res = await t.fetch(`/soap${query}`, {
    method: "POST",
    headers: { "content-type": version === "1.1" ? "text/xml" : "application/soap+xml" },
    body: `<e:Envelope xmlns:e="${NS[version]}" xmlns:c="urn:catalog"><e:Header>${header}</e:Header><e:Body>${body}</e:Body></e:Envelope>`,
  });
  return { status: res.status, type: res.headers.get("content-type"), text: await res.text() };
}

describe("backend SOAP (plan 46)", () => {
  it("décrit le service et importe son schéma", async () => {
    const wsdl = await (await t.fetch("/soap?wsdl")).text();
    assert.match(wsdl, /schemaLocation="\?xsd=types"/);
    assert.equal(wsdl.match(/<wsdl:port /g).length, 2);
    assert.match(await (await t.fetch("/soap?xsd=types")).text(), /name="GetProductRequest"/);
  });

  it("répond dans la version reçue, Faults comprises", async () => {
    const get = (id) => `<c:GetProductRequest><c:id>${id}</c:id></c:GetProductRequest>`;
    const found = await call(get(7), { version: "1.2" });
    assert.equal(found.status, 200);
    assert.match(found.type, /^application\/soap\+xml/);
    assert.match(found.text, /<c:id>7<\/c:id>/);
    const missing = await call(get(99));
    assert.equal(missing.status, 500);
    assert.match(missing.text, /<faultcode>s:Client<\/faultcode>/);
    const quiet = await call(get(99), { version: "1.2", query: "?fault=200" });
    assert.equal(quiet.status, 200);
    assert.match(quiet.text, /<s:Value>s:Sender<\/s:Value>/);
    assert.match((await call("<c:NopeRequest/>")).text, /inconnue : Nope/);
    assert.equal((await t.fetch("/soap", { method: "POST", body: "x" })).status, 415);
  });

  it("s'écarte du XSD avec ?invalid=1 (plan 54)", async () => {
    const get = "<c:GetProductRequest><c:id>7</c:id></c:GetProductRequest>";
    const bad = await call(get, { query: "?invalid=1" });
    assert.equal(bad.status, 200);
    assert.match(bad.text, /<c:id>pas-un-entier<\/c:id>/);
    assert.match((await call(get)).text, /<c:id>7<\/c:id>/);
  });

  it("pagine par numéro et par jeton", async () => {
    const list = (inner) =>
      call(`<c:ListProductsRequest>${inner}<c:pageSize>10</c:pageSize></c:ListProductsRequest>`);
    const last = await list("<c:page>3</c:page>");
    assert.equal(last.text.match(/<c:product>/g).length, 5);
    assert.doesNotMatch(last.text, /nextToken/);
    assert.match((await list("<c:token>t:10</c:token>")).text, /<c:nextToken>t:20</);
  });

  it("vérifie le UsernameToken, en texte et en digest", async () => {
    const token = (user, password, type, more = "") =>
      `<w:UsernameToken xmlns:w="urn:w"><w:Username>${user}</w:Username><w:Password Type="x#${type}">${password}</w:Password>${more}</w:UsernameToken>`;
    const ask = async (header) => (await call("<c:GetAccountRequest/>", { header })).status;
    assert.equal(await ask(token("demo", "s3cret", "PasswordText")), 200);
    assert.equal(await ask(token("demo", "non", "PasswordText")), 500);
    const nonce = Buffer.from("0123456789abcdef");
    const created = "2026-01-15T09:30:00Z";
    const digest = createHash("sha1").update(nonce).update(created).update("s3cret");
    const more = `<w:Nonce>${nonce.toString("base64")}</w:Nonce><w:Created>${created}</w:Created>`;
    assert.equal(await ask(token("demo", digest.digest("base64"), "PasswordDigest", more)), 200);
  });

  it("envoie et reçoit des pièces jointes MTOM", async () => {
    const photo = await call("<c:GetPhotoRequest><c:id>1</c:id></c:GetPhotoRequest>");
    assert.match(photo.type, /^multipart\/related/);
    assert.match(photo.text, /cid:photo@catalog/);
    const sent = await call(
      `<c:SendPhotoRequest><c:photo>${Buffer.from("abc").toString("base64")}</c:photo></c:SendPhotoRequest>`,
    );
    const hash = createHash("sha256").update("abc").digest("hex");
    assert.ok(sent.text.includes(hash));
    assert.match(sent.text, /<c:mtom>false</);
  });

  it("enregistre une commande", async () => {
    const order = await call(
      '<c:CreateOrderRequest><c:customer>A</c:customer><c:line productId="1" quantity="2"/></c:CreateOrderRequest>',
    );
    assert.match(order.text, /<c:orderId>ORD-1</);
  });
});
