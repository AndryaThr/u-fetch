// WS-Security avancé du backend SOAP (plan 46, lot P5) : vérification XML-DSig,
// déchiffrement XML-Enc et validation SAML 2.0, avec node:crypto seulement.
// L'analyseur XML et la canonisation exclusive (C14N 1.0 exc) reproduisent
// ceux de crates/uf-soap/src/wssec.rs : messages u-fetch, UTF-8, sans DTD.

import {
  constants,
  createDecipheriv,
  createHash,
  privateDecrypt,
  verify as verifySignature,
  X509Certificate,
} from "node:crypto";
import { readFileSync } from "node:fs";

export const DSIG_NS = "http://www.w3.org/2000/09/xmldsig#";
export const XENC_NS = "http://www.w3.org/2001/04/xmlenc#";
export const XENC11_NS = "http://www.w3.org/2009/xmlenc11#";
export const WSSE_NS =
  "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-secext-1.0.xsd";
export const WSU_NS =
  "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-utility-1.0.xsd";
export const SAML_NS = "urn:oasis:names:tc:SAML:2.0:assertion";

const XML_NS = "http://www.w3.org/XML/1998/namespace";
const C14N_EXC = "http://www.w3.org/2001/10/xml-exc-c14n#";
const ENVELOPED = "http://www.w3.org/2000/09/xmldsig#enveloped-signature";
const SHA256_URI = "http://www.w3.org/2001/04/xmlenc#sha256";
const RSA_SHA256_URI = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256";
const RSA_PSS_SHA256_URI = "http://www.w3.org/2007/05/xmldsig-more#sha256-rsa-MGF1";
const AES256_GCM_URI = "http://www.w3.org/2009/xmlenc11#aes256-gcm";
const RSA_OAEP_URI = "http://www.w3.org/2009/xmlenc11#rsa-oaep";
const AUDIENCE = "urn:catalog";
const SKEW_MS = 30_000;

const CERTS = new URL("../certs/", import.meta.url);
const trustedClient = new X509Certificate(readFileSync(new URL("client.crt", CERTS)));
const serverKey = readFileSync(new URL("server.key", CERTS), "utf8");

const ENTITIES = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" };

function unescapeXml(text) {
  return text.replace(/&(#x[0-9a-fA-F]+|#[0-9]+|[A-Za-z]+);/g, (whole, name) => {
    if (name[0] === "#") {
      const code =
        name[1] === "x" ? Number.parseInt(name.slice(2), 16) : Number.parseInt(name.slice(1), 10);
      return Number.isFinite(code) ? String.fromCodePoint(code) : whole;
    }
    return ENTITIES[name] ?? whole;
  });
}

function splitName(name) {
  const colon = name.indexOf(":");
  return colon === -1
    ? { prefix: "", local: name }
    : { prefix: name.slice(0, colon), local: name.slice(colon + 1) };
}

/**
 * Arbre XML minimal : { name, prefix, local, ns, attrs, children, scope,
 * start, openEnd, closeStart, end, selfClosing }. Les textes sont des chaînes.
 */
export function parseXml(xml) {
  let at = 0;
  const document = { children: [] };
  const stack = [document];
  const scopes = [new Map()];
  const addText = (text) => {
    if (text) stack[stack.length - 1].children.push(text);
  };
  while (at < xml.length) {
    const lt = xml.indexOf("<", at);
    if (lt === -1) {
      addText(unescapeXml(xml.slice(at)));
      break;
    }
    if (lt > at) addText(unescapeXml(xml.slice(at, lt)));
    if (xml.startsWith("<!--", lt)) {
      const end = xml.indexOf("-->", lt + 4);
      if (end === -1) throw new Error("commentaire non terminé");
      at = end + 3;
      continue;
    }
    if (xml.startsWith("<![CDATA[", lt)) {
      const end = xml.indexOf("]]>", lt + 9);
      if (end === -1) throw new Error("CDATA non terminé");
      addText(xml.slice(lt + 9, end));
      at = end + 3;
      continue;
    }
    if (xml.startsWith("<?", lt)) {
      const end = xml.indexOf("?>", lt + 2);
      if (end === -1) throw new Error("instruction non terminée");
      at = end + 2;
      continue;
    }
    if (xml.startsWith("<!", lt)) throw new Error("DTD interdite");
    if (xml[lt + 1] === "/") {
      const gt = xml.indexOf(">", lt + 2);
      if (gt === -1) throw new Error("balise de fin non terminée");
      const closing = xml.slice(lt + 2, gt).trim();
      const element = stack.pop();
      if (!element || closing !== element.name)
        throw new Error("balise de fin inattendue : " + closing);
      scopes.pop();
      element.closeStart = lt;
      element.end = gt + 1;
      at = gt + 1;
      continue;
    }
    let gt = lt + 1;
    let quote = null;
    for (; gt < xml.length; gt++) {
      const c = xml[gt];
      if (quote) {
        if (c === quote) quote = null;
      } else if (c === '"' || c === "'") quote = c;
      else if (c === ">") break;
    }
    if (gt >= xml.length) throw new Error("balise ouvrante non terminée");
    let raw = xml.slice(lt + 1, gt);
    const selfClosing = raw.trimEnd().endsWith("/");
    if (selfClosing) raw = raw.trimEnd().slice(0, -1);
    const space = raw.search(/\s/);
    const name = (space === -1 ? raw : raw.slice(0, space)).trim();
    const attrText = space === -1 ? "" : raw.slice(space);
    const rawAttrs = [];
    let i = 0;
    while (i < attrText.length) {
      while (i < attrText.length && /\s/.test(attrText[i])) i++;
      if (i >= attrText.length) break;
      const eq = attrText.indexOf("=", i);
      if (eq === -1) throw new Error("attribut sans valeur : " + attrText.slice(i));
      const attrName = attrText.slice(i, eq).trim();
      i = eq + 1;
      while (/\s/.test(attrText[i] ?? "")) i++;
      const delimiter = attrText[i];
      if (delimiter !== '"' && delimiter !== "'") throw new Error("attribut sans guillemets");
      const close = attrText.indexOf(delimiter, i + 1);
      if (close === -1) throw new Error("attribut non terminé");
      rawAttrs.push({ name: attrName, value: unescapeXml(attrText.slice(i + 1, close)) });
      i = close + 1;
    }
    const scope = new Map(scopes[scopes.length - 1]);
    for (const attribute of rawAttrs) {
      if (attribute.name === "xmlns") scope.set("", attribute.value);
      else if (attribute.name.startsWith("xmlns:"))
        scope.set(attribute.name.slice(6), attribute.value);
    }
    const resolved = splitName(name);
    const ns = resolved.prefix
      ? resolved.prefix === "xml"
        ? XML_NS
        : scope.get(resolved.prefix)
      : (scope.get("") ?? "");
    if (ns === undefined) throw new Error("préfixe non déclaré : " + resolved.prefix);
    const attributes = [];
    for (const attribute of rawAttrs) {
      if (attribute.name === "xmlns" || attribute.name.startsWith("xmlns:")) continue;
      const attrName = splitName(attribute.name);
      const attrNs = attrName.prefix
        ? attrName.prefix === "xml"
          ? XML_NS
          : scope.get(attrName.prefix)
        : "";
      if (attrNs === undefined) throw new Error("préfixe non déclaré : " + attrName.prefix);
      attributes.push({
        name: attribute.name,
        prefix: attrName.prefix,
        local: attrName.local,
        ns: attrNs,
        value: attribute.value,
      });
    }
    const element = {
      name,
      prefix: resolved.prefix,
      local: resolved.local,
      ns,
      attrs: attributes,
      children: [],
      scope,
      start: lt,
      openEnd: gt + 1,
      closeStart: null,
      end: null,
      selfClosing,
    };
    stack[stack.length - 1].children.push(element);
    if (selfClosing) {
      element.closeStart = gt + 1;
      element.end = gt + 1;
    } else {
      stack.push(element);
      scopes.push(scope);
    }
    at = gt + 1;
  }
  if (stack.length !== 1) throw new Error("élément non fermé");
  const roots = document.children.filter((child) => typeof child !== "string");
  if (roots.length !== 1) throw new Error("racine XML unique attendue");
  return roots[0];
}

function escapeText(text) {
  return text.replace(/[&<>\r]/g, (c) =>
    c === "&" ? "&amp;" : c === "<" ? "&lt;" : c === ">" ? "&gt;" : "&#xD;",
  );
}

function escapeAttr(text) {
  return text.replace(/[&<"\t\n\r]/g, (c) => {
    if (c === "&") return "&amp;";
    if (c === "<") return "&lt;";
    if (c === '"') return "&quot;";
    if (c === "\t") return "&#x9;";
    if (c === "\n") return "&#xA;";
    return "&#xD;";
  });
}

function canonicalElement(element, inherited, enveloped) {
  if (element === enveloped) return "";
  const visible = new Map();
  if (!element.prefix) {
    if (element.ns || inherited.get("")) visible.set("", element.ns);
  } else if (element.prefix !== "xml") visible.set(element.prefix, element.ns);
  const attributes = [...element.attrs].sort((a, b) => {
    if (a.ns !== b.ns) return a.ns < b.ns ? -1 : 1;
    if (a.local !== b.local) return a.local < b.local ? -1 : 1;
    return 0;
  });
  for (const { prefix, ns } of attributes) {
    if (prefix && prefix !== "xml") visible.set(prefix, ns);
  }
  const next = new Map(inherited);
  let out = "<" + element.name;
  for (const [prefix, ns] of [...visible].sort((a, b) => (a[0] < b[0] ? -1 : 1))) {
    if (inherited.get(prefix) === ns) continue;
    next.set(prefix, ns);
    out += (prefix ? " xmlns:" + prefix : " xmlns") + '="' + escapeAttr(ns) + '"';
  }
  for (const attribute of attributes)
    out += " " + attribute.name + '="' + escapeAttr(attribute.value) + '"';
  out += ">";
  for (const child of element.children) {
    out += typeof child === "string" ? escapeText(child) : canonicalElement(child, next, enveloped);
  }
  return out + "</" + element.name + ">";
}

/**
 * Canonisation exclusive. `enveloped` : la ds:Signature à retirer
 * (transformation enveloped-signature), celle qui porte la référence.
 */
export function canonicalExclusive(element, enveloped = null) {
  return canonicalElement(element, new Map(), enveloped);
}

function textOf(element) {
  let text = "";
  for (const child of element.children) text += typeof child === "string" ? child : textOf(child);
  return text;
}

function attr(element, name) {
  return element?.attrs.find((attribute) => !attribute.ns && attribute.local === name)?.value;
}

function child(element, ns, local) {
  return element?.children.find(
    (candidate) =>
      typeof candidate !== "string" && candidate.ns === ns && candidate.local === local,
  );
}

function firstDescendant(element, ns, local) {
  if (!element) return undefined;
  if (element.ns === ns && element.local === local) return element;
  for (const candidate of element.children) {
    if (typeof candidate === "string") continue;
    const found = firstDescendant(candidate, ns, local);
    if (found) return found;
  }
  return undefined;
}

function allDescendants(element, ns, local, out = []) {
  if (element.ns === ns && element.local === local) out.push(element);
  for (const candidate of element.children) {
    if (typeof candidate !== "string") allDescendants(candidate, ns, local, out);
  }
  return out;
}

function byId(element, id) {
  if (
    element.attrs.some(
      (attribute) =>
        (attribute.local === "Id" || attribute.local === "ID" || attribute.local === "id") &&
        attribute.value === id,
    )
  ) {
    return element;
  }
  for (const candidate of element.children) {
    if (typeof candidate === "string") continue;
    const found = byId(candidate, id);
    if (found) return found;
  }
  return undefined;
}

function digestOf(element, enveloped) {
  return createHash("sha256")
    .update(canonicalExclusive(element, enveloped), "utf8")
    .digest("base64");
}

function verifyReference(root, signature, reference) {
  const uri = attr(reference, "URI") ?? "";
  if (!uri.startsWith("#")) throw new Error("référence sans identifiant local : " + uri);
  const id = uri.slice(1);
  let enveloped = null;
  const transforms = child(reference, DSIG_NS, "Transforms");
  for (const transform of transforms?.children ?? []) {
    if (typeof transform === "string" || transform.local !== "Transform") continue;
    const algorithm = attr(transform, "Algorithm");
    if (algorithm === ENVELOPED) enveloped = signature;
    else if (algorithm === C14N_EXC) continue;
    else throw new Error("transformation XML-DSig non prise en charge : " + algorithm);
  }
  if (attr(child(reference, DSIG_NS, "DigestMethod"), "Algorithm") !== SHA256_URI) {
    throw new Error("condensat XML-DSig non pris en charge");
  }
  const target = byId(root, id);
  if (!target) throw new Error("élément référencé introuvable : #" + id);
  const expected = textOf(child(reference, DSIG_NS, "DigestValue")).trim();
  if (digestOf(target, enveloped) !== expected) {
    throw new Error("condensat XML-DSig invalide pour #" + id);
  }
}

function verifyOne(root, signature) {
  const signedInfo = child(signature, DSIG_NS, "SignedInfo");
  if (!signedInfo) throw new Error("SignedInfo absent");
  if (attr(child(signedInfo, DSIG_NS, "CanonicalizationMethod"), "Algorithm") !== C14N_EXC) {
    throw new Error("canonisation XML-DSig non prise en charge");
  }
  const method = attr(child(signedInfo, DSIG_NS, "SignatureMethod"), "Algorithm");
  const value = Buffer.from(textOf(child(signature, DSIG_NS, "SignatureValue")).trim(), "base64");
  // Certificat dans KeyInfo (SAML), ou jeton de l'en-tête visé par KeyInfo.
  let certElement = firstDescendant(signature, DSIG_NS, "X509Certificate");
  if (!certElement) {
    const uri = attr(firstDescendant(signature, WSSE_NS, "Reference"), "URI") ?? "";
    const token = uri.startsWith("#") ? byId(root, uri.slice(1)) : undefined;
    if (token?.ns === WSSE_NS && token.local === "BinarySecurityToken") certElement = token;
  }
  if (!certElement) throw new Error("certificat X.509 absent de KeyInfo");
  const certificate = new X509Certificate(Buffer.from(textOf(certElement).trim(), "base64"));
  if (!certificate.raw.equals(trustedClient.raw)) {
    throw new Error("certificat de signature non approuvé");
  }
  const canonical = canonicalExclusive(signedInfo);
  let valid = false;
  if (method === RSA_SHA256_URI) {
    valid = verifySignature(
      "sha256",
      Buffer.from(canonical, "utf8"),
      { key: certificate.publicKey, padding: constants.RSA_PKCS1_PADDING },
      value,
    );
  } else if (method === RSA_PSS_SHA256_URI) {
    valid = verifySignature(
      "sha256",
      Buffer.from(canonical, "utf8"),
      { key: certificate.publicKey, padding: constants.RSA_PKCS1_PSS_PADDING, saltLength: 32 },
      value,
    );
  } else {
    throw new Error("algorithme de signature non pris en charge : " + method);
  }
  if (!valid) throw new Error("SignatureValue invalide");
  const references = signedInfo.children.filter(
    (candidate) =>
      typeof candidate !== "string" && candidate.ns === DSIG_NS && candidate.local === "Reference",
  );
  if (references.length === 0) throw new Error("SignedInfo ne référence aucun élément");
  for (const reference of references) verifyReference(root, signature, reference);
}

function referenceUris(signedInfo) {
  const out = [];
  for (const candidate of signedInfo.children) {
    if (typeof candidate === "string" || candidate.local !== "Reference") continue;
    const uri = attr(candidate, "URI") ?? "";
    if (uri.startsWith("#")) out.push(uri.slice(1));
  }
  return out;
}

/** Vérifie toutes les signatures ds:Signature (certificat client de test). */
export function verifySignatures(root) {
  const signatures = allDescendants(root, DSIG_NS, "Signature");
  for (const signature of signatures) verifyOne(root, signature);
  return signatures.length;
}

function soapBody(root) {
  if (
    (root.ns === "http://schemas.xmlsoap.org/soap/envelope/" ||
      root.ns === "http://www.w3.org/2003/05/soap-envelope") &&
    root.local === "Envelope"
  ) {
    return child(root, root.ns, "Body");
  }
  return undefined;
}

function validateAssertion(assertion, recipient) {
  if (attr(assertion, "Version") !== "2.0") throw new Error("assertion SAML 2.0 attendue");
  if (!attr(assertion, "ID")) throw new Error("assertion SAML sans ID");
  const now = Date.now();
  const issueInstant = Date.parse(attr(assertion, "IssueInstant") ?? "");
  if (!Number.isFinite(issueInstant)) throw new Error("IssueInstant SAML invalide");
  const issuer = firstDescendant(assertion, SAML_NS, "Issuer");
  if (!issuer || !textOf(issuer).trim()) throw new Error("émetteur SAML absent");
  const nameId = firstDescendant(assertion, SAML_NS, "NameID");
  if (!nameId || !textOf(nameId).trim()) throw new Error("sujet SAML absent");
  const audiences = allDescendants(assertion, SAML_NS, "Audience").map((element) =>
    textOf(element).trim(),
  );
  if (!audiences.includes(AUDIENCE)) throw new Error("audience SAML refusée");
  const conditions = firstDescendant(assertion, SAML_NS, "Conditions");
  if (!conditions) throw new Error("Conditions SAML absentes");
  const notBefore = Date.parse(attr(conditions, "NotBefore") ?? "");
  const notOnOrAfter = Date.parse(attr(conditions, "NotOnOrAfter") ?? "");
  if (!Number.isFinite(notBefore) || !Number.isFinite(notOnOrAfter)) {
    throw new Error("Conditions SAML sans dates valides");
  }
  if (notBefore > now + SKEW_MS) throw new Error("assertion SAML pas encore valide");
  if (notOnOrAfter <= now) throw new Error("assertion SAML expirée");
  const confirmation = firstDescendant(assertion, SAML_NS, "SubjectConfirmationData");
  if (confirmation) {
    const recipientValue = attr(confirmation, "Recipient");
    if (recipient && recipientValue !== recipient) throw new Error("destinataire SAML refusé");
    const confirmationExpiry = Date.parse(attr(confirmation, "NotOnOrAfter") ?? "");
    if (Number.isFinite(confirmationExpiry) && confirmationExpiry <= now) {
      throw new Error("confirmation du sujet SAML expirée");
    }
  }
  return { issuer: textOf(issuer).trim(), id: attr(assertion, "ID") };
}

/** Valide toutes les assertions SAML du header wsse:Security. */
export function validateSaml(root, recipient) {
  const security = firstDescendant(root, WSSE_NS, "Security");
  const assertions = allDescendants(root, SAML_NS, "Assertion");
  if (assertions.length === 0) return [];
  if (!security) throw new Error("assertion SAML hors wsse:Security");
  const inSecurity = allDescendants(security, SAML_NS, "Assertion");
  if (inSecurity.length !== assertions.length) throw new Error("assertion SAML hors wsse:Security");
  return assertions.map((assertion) => validateAssertion(assertion, recipient));
}

function decryptEnvelope(xml, security, body, encrypted) {
  if (attr(child(encrypted, XENC_NS, "EncryptionMethod"), "Algorithm") !== AES256_GCM_URI) {
    throw new Error("algorithme AES du corps non pris en charge");
  }
  const cipherValue = child(child(encrypted, XENC_NS, "CipherData"), XENC_NS, "CipherValue");
  if (!cipherValue) throw new Error("CipherValue du corps absent");
  const blob = Buffer.from(textOf(cipherValue).trim(), "base64");
  if (blob.length < 12 + 16) throw new Error("CipherValue du corps trop court");
  const encryptedKey = child(security, XENC_NS, "EncryptedKey");
  if (!encryptedKey) throw new Error("EncryptedKey absent");
  if (attr(child(encryptedKey, XENC_NS, "EncryptionMethod"), "Algorithm") !== RSA_OAEP_URI) {
    throw new Error("algorithme RSA du corps non pris en charge");
  }
  const keyCipher = child(child(encryptedKey, XENC_NS, "CipherData"), XENC_NS, "CipherValue");
  if (!keyCipher) throw new Error("CipherValue de la clé absent");
  const wrapped = Buffer.from(textOf(keyCipher).trim(), "base64");
  let symmetric;
  try {
    symmetric = privateDecrypt(
      { key: serverKey, padding: constants.RSA_PKCS1_OAEP_PADDING, oaepHash: "sha256" },
      wrapped,
    );
  } catch (error) {
    throw new Error("déchiffrement RSA-OAEP refusé : " + error.message);
  }
  const decipher = createDecipheriv("aes-256-gcm", symmetric, blob.subarray(0, 12));
  decipher.setAuthTag(blob.subarray(blob.length - 16));
  let plaintext;
  try {
    plaintext = Buffer.concat([
      decipher.update(blob.subarray(12, blob.length - 16)),
      decipher.final(),
    ]);
  } catch (error) {
    throw new Error("déchiffrement AES-GCM refusé : " + error.message);
  }
  const inner = plaintext.toString("utf8");
  if (body.selfClosing) throw new Error("Body auto-fermant inattendu");
  return xml.slice(0, body.openEnd) + inner + xml.slice(body.closeStart);
}

function assertBodySigned(root, signatures) {
  const body = soapBody(root);
  if (!body) throw new Error("Body SOAP absent");
  const idAttribute = body.attrs.find(
    (attribute) => attribute.local === "Id" || attribute.local === "ID",
  );
  if (!idAttribute) throw new Error("Body signé sans identifiant");
  const ids = new Set();
  for (const signature of signatures) {
    const signedInfo = child(signature, DSIG_NS, "SignedInfo");
    if (signedInfo) for (const id of referenceUris(signedInfo)) ids.add(id);
  }
  if (!ids.has(idAttribute.value)) throw new Error("la signature ne couvre pas le Body");
}

/**
 * Contrôle WS-Security avancé d'une requête SOAP : signature (certificat
 * client de test), SAML (audience du catalogue, dates, destinataire) puis
 * déchiffrement du Body. Renvoie le XML (avec le Body déchiffré).
 */
export function secureRequest(xml, { recipient } = {}) {
  if (!/<(?:[\w.-]+:)?(?:Security|EncryptedData|Signature|Assertion)[\s/>]/.test(xml)) return xml;
  const root = parseXml(xml);
  const security = firstDescendant(root, WSSE_NS, "Security");
  const signatures = allDescendants(root, DSIG_NS, "Signature");
  const assertions = allDescendants(root, SAML_NS, "Assertion");
  if (security && assertions.length > 0) validateSaml(root, recipient);
  else if (assertions.length > 0) throw new Error("assertion SAML hors wsse:Security");
  if (signatures.length > 0) {
    verifySignatures(root);
    assertBodySigned(root, signatures);
  }
  const body = soapBody(root);
  if (!body) return xml;
  const encrypted = body.children.find(
    (candidate) =>
      typeof candidate !== "string" &&
      candidate.ns === XENC_NS &&
      candidate.local === "EncryptedData",
  );
  if (!encrypted) return xml;
  return decryptEnvelope(xml, security, body, encrypted);
}
