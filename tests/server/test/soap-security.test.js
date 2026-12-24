import assert from "node:assert/strict";
import {
  constants,
  createCipheriv,
  createHash,
  createPublicKey,
  createSign,
  randomBytes,
  publicEncrypt,
} from "node:crypto";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import { canonicalExclusive, parseXml } from "../src/soap-security.js";
import { useServer } from "./helpers.js";

const t = useServer({ productCount: 25 });
const SOAP11 = "http://schemas.xmlsoap.org/soap/envelope/";
const WSSE = "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-secext-1.0.xsd";
const WSU = "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-utility-1.0.xsd";
const DS = "http://www.w3.org/2000/09/xmldsig#";
const XENC = "http://www.w3.org/2001/04/xmlenc#";
const SAML = "urn:oasis:names:tc:SAML:2.0:assertion";
const C14N = "http://www.w3.org/2001/10/xml-exc-c14n#";
const SHA256_URI = "http://www.w3.org/2001/04/xmlenc#sha256";
const RSA_SHA256 = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256";
const AES_GCM = "http://www.w3.org/2009/xmlenc11#aes256-gcm";
const RSA_OAEP = "http://www.w3.org/2009/xmlenc11#rsa-oaep";

const keyText = readFileSync(new URL("../certs/client.key", import.meta.url), "utf8");
const certText = readFileSync(new URL("../certs/client.crt", import.meta.url), "utf8");
const serverCertText = readFileSync(new URL("../certs/server.crt", import.meta.url), "utf8");
const certB64 = certText.replace(/-----[^-]+-----/g, "").replace(/\s+/g, "");

function find(element, local) {
  if (element.local === local) return element;
  for (const child of element.children) {
    if (typeof child === "string") continue;
    const found = find(child, local);
    if (found) return found;
  }
  return undefined;
}

function stamps(validity = 300) {
  const now = new Date();
  const created = now.toISOString().replace(/\.\d{3}Z$/, "Z");
  const expires = new Date(now.getTime() + validity * 1000).toISOString().replace(/\.\d{3}Z$/, "Z");
  return { created, expires };
}

function envelope(header, body) {
  return (
    '<?xml version="1.0" encoding="UTF-8"?>' +
    '<e:Envelope xmlns:e="' +
    SOAP11 +
    '" xmlns:c="urn:catalog"><e:Header>' +
    (header ?? "") +
    '</e:Header><e:Body xmlns:wsu="' +
    WSU +
    '" wsu:Id="Body-1">' +
    body +
    "</e:Body></e:Envelope>"
  );
}

function security(inner) {
  return (
    '<wsse:Security xmlns:wsse="' + WSSE + '" xmlns:wsu="' + WSU + '">' + inner + "</wsse:Security>"
  );
}

function timestampBlock() {
  const { created, expires } = stamps();
  return (
    '<wsu:Timestamp wsu:Id="TS-1"><wsu:Created>' +
    created +
    "</wsu:Created><wsu:Expires>" +
    expires +
    "</wsu:Expires></wsu:Timestamp>"
  );
}

function assertion({
  issuer = "https://client.example/idp",
  audience = "urn:catalog",
  subject = "demo",
  recipient,
  validity = 300,
} = {}) {
  const { created, expires } = stamps(validity);
  return (
    '<saml:Assertion xmlns:saml="' +
    SAML +
    '" ID="Assertion-1" Version="2.0" IssueInstant="' +
    created +
    '">' +
    "<saml:Issuer>" +
    issuer +
    "</saml:Issuer>" +
    "<saml:Subject><saml:NameID>" +
    subject +
    '</saml:NameID><saml:SubjectConfirmation Method="urn:oasis:names:tc:SAML:2.0:cm:bearer">' +
    '<saml:SubjectConfirmationData NotOnOrAfter="' +
    expires +
    '" Recipient="' +
    recipient +
    '"/></saml:SubjectConfirmation></saml:Subject>' +
    '<saml:Conditions NotBefore="' +
    created +
    '" NotOnOrAfter="' +
    expires +
    '"><saml:AudienceRestriction><saml:Audience>' +
    audience +
    "</saml:Audience></saml:AudienceRestriction></saml:Conditions>" +
    "</saml:Assertion>"
  );
}

function reference(id, digest) {
  return (
    '<ds:Reference URI="#' +
    id +
    '"><ds:Transforms><ds:Transform Algorithm="' +
    C14N +
    '"/></ds:Transforms><ds:DigestMethod Algorithm="' +
    SHA256_URI +
    '"/><ds:DigestValue>' +
    digest +
    "</ds:DigestValue></ds:Reference>"
  );
}

function digestOf(element) {
  return createHash("sha256").update(canonicalExclusive(element), "utf8").digest("base64");
}

function signEnvelope(xml) {
  const root = parseXml(xml);
  const parts = [
    reference("Body-1", digestOf(find(root, "Body"))),
    reference("TS-1", digestOf(find(root, "Timestamp"))),
  ];
  const signedInfo =
    '<ds:SignedInfo xmlns:ds="' +
    DS +
    '"><ds:CanonicalizationMethod Algorithm="' +
    C14N +
    '"/><ds:SignatureMethod Algorithm="' +
    RSA_SHA256 +
    '"/>' +
    parts.join("") +
    "</ds:SignedInfo>";
  const canonical = canonicalExclusive(parseXml(signedInfo));
  const signature = createSign("sha256").update(canonical, "utf8").sign(keyText, "base64");
  const block =
    '<wsse:BinarySecurityToken wsu:Id="X509-1">' +
    certB64 +
    "</wsse:BinarySecurityToken>" +
    '<ds:Signature xmlns:ds="' +
    DS +
    '" Id="Sig-1">' +
    signedInfo +
    "<ds:SignatureValue>" +
    signature +
    "</ds:SignatureValue>" +
    '<ds:KeyInfo><wsse:SecurityTokenReference><wsse:Reference URI="#X509-1"/></wsse:SecurityTokenReference></ds:KeyInfo></ds:Signature>';
  return xml.replace("</wsse:Security>", block + "</wsse:Security>");
}

function encryptBody(xml) {
  const root = parseXml(xml);
  const body = find(root, "Body");
  const inner = xml.slice(body.openEnd, body.closeStart);
  const key = randomBytes(32);
  const nonce = randomBytes(12);
  const cipher = createCipheriv("aes-256-gcm", key, nonce);
  const ciphertext = Buffer.concat([
    cipher.update(inner, "utf8"),
    cipher.final(),
    cipher.getAuthTag(),
  ]);
  const blob = Buffer.concat([nonce, ciphertext]);
  const encryptedKey = publicEncrypt(
    {
      key: createPublicKey(serverCertText),
      padding: constants.RSA_PKCS1_OAEP_PADDING,
      oaepHash: "sha256",
    },
    key,
  );
  const encryptedKeyBlock =
    '<xenc:EncryptedKey xmlns:xenc="' +
    XENC +
    '" Id="EK-1"><xenc:EncryptionMethod Algorithm="' +
    RSA_OAEP +
    '"/>' +
    "<xenc:CipherData><xenc:CipherValue>" +
    encryptedKey.toString("base64") +
    "</xenc:CipherValue></xenc:CipherData>" +
    '<xenc:ReferenceList><xenc:DataReference URI="#ED-1"/></xenc:ReferenceList></xenc:EncryptedKey>';
  const block =
    '<xenc:EncryptedData xmlns:xenc="' +
    XENC +
    '" Id="ED-1" Type="http://www.w3.org/2001/04/xmlenc#Content">' +
    '<xenc:EncryptionMethod Algorithm="' +
    AES_GCM +
    '"/>' +
    "<xenc:CipherData><xenc:CipherValue>" +
    blob.toString("base64") +
    "</xenc:CipherValue></xenc:CipherData></xenc:EncryptedData>";
  return (xml.slice(0, body.openEnd) + block + xml.slice(body.closeStart)).replace(
    "</wsse:Security>",
    encryptedKeyBlock + "</wsse:Security>",
  );
}

async function call(xml) {
  const res = await t.fetch("/soap", {
    method: "POST",
    headers: { "content-type": "text/xml" },
    body: xml,
  });
  return { status: res.status, text: await res.text() };
}

const product = "<c:GetProductRequest><c:id>7</c:id></c:GetProductRequest>";

describe("backend SOAP : WS-Security avancé (plan 46, lot P5)", () => {
  it("vérifie une signature X.509 RSA-SHA256 enveloppée", async () => {
    const xml = signEnvelope(envelope(security(timestampBlock()), product));
    const ok = await call(xml);
    assert.equal(ok.status, 200, ok.text);
    assert.match(ok.text, /<c:id>7<\/c:id>/);
    const tampered = xml.replace("<c:id>7</c:id>", "<c:id>8</c:id>");
    const bad = await call(tampered);
    assert.equal(bad.status, 500);
    assert.match(bad.text, /<c:error>InvalidSecurity<\/c:error>/);
    assert.match(bad.text, /condensat XML-DSig invalide pour #Body-1/);
  });

  it("accepte une assertion SAML 2.0 et rejette une audience étrangère", async () => {
    const recipient = t.url + "/soap";
    const ok = await call(envelope(security(assertion({ recipient })), product));
    assert.equal(ok.status, 200, ok.text);
    const wrong = await call(
      envelope(security(assertion({ recipient, audience: "urn:autre" })), product),
    );
    assert.equal(wrong.status, 500);
    assert.match(wrong.text, /audience SAML refusée/);
    const expired = await call(
      envelope(security(assertion({ recipient, validity: -60 })), product),
    );
    assert.equal(expired.status, 500);
    assert.match(expired.text, /expirée/);
  });

  it("déchiffre un Body XML-Enc AES-256-GCM avec une clé RSA-OAEP", async () => {
    const xml = encryptBody(envelope(security(timestampBlock()), product));
    assert.doesNotMatch(xml, /GetProductRequest/);
    const ok = await call(xml);
    assert.equal(ok.status, 200, ok.text);
    assert.match(ok.text, /<c:id>7<\/c:id>/);
    let last = null;
    for (const found of xml.matchAll(/<xenc:CipherValue>([^<]*)<\/xenc:CipherValue>/g))
      last = found;
    const value = last[1];
    const flipped = "A" + value.slice(1);
    const tampered =
      xml.slice(0, last.index) +
      "<xenc:CipherValue>" +
      flipped +
      "</xenc:CipherValue>" +
      xml.slice(last.index + last[0].length);
    const bad = await call(tampered);
    assert.equal(bad.status, 500);
    assert.match(bad.text, /AES-GCM/);
  });

  it("accepte une enveloppe à la fois chiffrée, signée et SAML", async () => {
    const recipient = t.url + "/soap";
    const encrypted = encryptBody(
      envelope(security(timestampBlock() + assertion({ recipient })), product),
    );
    const signed = signEnvelope(encrypted);
    const ok = await call(signed);
    assert.equal(ok.status, 200, ok.text);
    assert.match(ok.text, /<c:id>7<\/c:id>/);
  });
});
