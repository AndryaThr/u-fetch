import { createHash } from "node:crypto";
import { parseMultipart } from "../content.js";
import { HttpError } from "../http.js";
import { secureRequest } from "../soap-security.js";
import { product } from "./auth.js";

/**
 * Service SOAP 1.1 et 1.2 (plan 46) : WSDL et XSD importé, produits paginés, Faults,
 * UsernameToken et MTOM. Les messages sont courts et connus : lus par motifs, sans
 * analyseur XML.
 */
const NS = "urn:catalog";
const ENVELOPES = {
  1.1: "http://schemas.xmlsoap.org/soap/envelope/",
  1.2: "http://www.w3.org/2003/05/soap-envelope",
};
const USER = { name: "demo", password: "s3cret" };
const PHOTO = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0xff]);
const OPERATIONS = [
  ["GetProduct", "Produit par identifiant ; Fault s'il n'existe pas"],
  ["ListProducts", "Page de produits, par numéro ou par jeton"],
  ["CreateOrder", "Commande d'un ou plusieurs produits"],
  ["GetAccount", "Compte du UsernameToken"],
  ["GetPhoto", "Photo en pièce jointe MTOM"],
  ["SendPhoto", "Empreinte de la photo reçue"],
];

const XSD = `<?xml version="1.0" encoding="UTF-8"?>
<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns="${NS}" targetNamespace="${NS}" elementFormDefault="qualified">
  <xs:simpleType name="Category">
    <xs:restriction base="xs:string">
      <xs:enumeration value="BOOKS"/><xs:enumeration value="TOOLS"/><xs:enumeration value="CLOTHING"/>
    </xs:restriction>
  </xs:simpleType>
  <xs:simpleType name="Quantity">
    <xs:restriction base="xs:int"><xs:minInclusive value="1"/><xs:maxInclusive value="99"/></xs:restriction>
  </xs:simpleType>
  <xs:complexType name="Product">
    <xs:sequence>
      <xs:element name="id" type="xs:int"/>
      <xs:element name="name" type="xs:string"/>
      <xs:element name="price" type="xs:decimal"/>
    </xs:sequence>
  </xs:complexType>
  <xs:element name="GetProductRequest"><xs:complexType><xs:sequence>
    <xs:element name="id" type="xs:int"><xs:annotation><xs:documentation>Identifiant du produit</xs:documentation></xs:annotation></xs:element>
  </xs:sequence></xs:complexType></xs:element>
  <xs:element name="GetProductResponse"><xs:complexType><xs:sequence>
    <xs:element name="product" type="Product"/>
  </xs:sequence></xs:complexType></xs:element>
  <xs:element name="ListProductsRequest"><xs:complexType><xs:sequence>
    <xs:element name="page" type="xs:int" minOccurs="0"/>
    <xs:element name="token" type="xs:string" minOccurs="0"/>
    <xs:element name="pageSize" type="Quantity" minOccurs="0"/>
    <xs:element name="category" type="Category" minOccurs="0"/>
  </xs:sequence></xs:complexType></xs:element>
  <xs:element name="ListProductsResponse"><xs:complexType><xs:sequence>
    <xs:element name="product" type="Product" minOccurs="0" maxOccurs="unbounded"/>
    <xs:element name="nextToken" type="xs:string" minOccurs="0"/>
    <xs:element name="total" type="xs:int"/>
  </xs:sequence></xs:complexType></xs:element>
  <xs:element name="CreateOrderRequest"><xs:complexType><xs:sequence>
    <xs:element name="customer" type="xs:string"/>
    <xs:element name="line" maxOccurs="unbounded"><xs:complexType>
      <xs:attribute name="productId" type="xs:int" use="required"/>
      <xs:attribute name="quantity" type="Quantity" use="required"/>
    </xs:complexType></xs:element>
  </xs:sequence></xs:complexType></xs:element>
  <xs:element name="CreateOrderResponse"><xs:complexType><xs:sequence>
    <xs:element name="orderId" type="xs:string"/><xs:element name="lines" type="xs:int"/>
  </xs:sequence></xs:complexType></xs:element>
  <xs:element name="GetAccountRequest"><xs:complexType/></xs:element>
  <xs:element name="GetAccountResponse"><xs:complexType><xs:sequence>
    <xs:element name="user" type="xs:string"/>
  </xs:sequence></xs:complexType></xs:element>
  <xs:element name="GetPhotoRequest"><xs:complexType><xs:sequence>
    <xs:element name="id" type="xs:int"/>
  </xs:sequence></xs:complexType></xs:element>
  <xs:element name="GetPhotoResponse"><xs:complexType><xs:sequence>
    <xs:element name="photo" type="xs:base64Binary"/>
  </xs:sequence></xs:complexType></xs:element>
  <xs:element name="SendPhotoRequest"><xs:complexType><xs:sequence>
    <xs:element name="photo" type="xs:base64Binary"/>
  </xs:sequence></xs:complexType></xs:element>
  <xs:element name="SendPhotoResponse"><xs:complexType><xs:sequence>
    <xs:element name="sha256" type="xs:string"/><xs:element name="mtom" type="xs:boolean"/>
  </xs:sequence></xs:complexType></xs:element>
</xs:schema>
`;

function wsdl(base) {
  const each = (render) => OPERATIONS.map(([name, doc]) => render(name, doc)).join("\n");
  const binding = (id, prefix) => `  <wsdl:binding name="Catalog${id}" type="tns:Catalog">
    <${prefix}:binding style="document" transport="http://schemas.xmlsoap.org/soap/http"/>
${each(
  (name) => `    <wsdl:operation name="${name}">
      <${prefix}:operation soapAction="${NS}#${name}"/>
      <wsdl:input><${prefix}:body use="literal"/></wsdl:input>
      <wsdl:output><${prefix}:body use="literal"/></wsdl:output>
    </wsdl:operation>`,
)}
  </wsdl:binding>`;
  return `<?xml version="1.0" encoding="UTF-8"?>
<wsdl:definitions name="Catalog" targetNamespace="${NS}" xmlns:tns="${NS}" xmlns:cat="${NS}"
    xmlns:wsdl="http://schemas.xmlsoap.org/wsdl/" xmlns:soap="http://schemas.xmlsoap.org/wsdl/soap/"
    xmlns:soap12="http://schemas.xmlsoap.org/wsdl/soap12/">
  <wsdl:types>
    <xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema">
      <xs:import namespace="${NS}" schemaLocation="?xsd=types"/>
    </xs:schema>
  </wsdl:types>
${each(
  (
    name,
  ) => `  <wsdl:message name="${name}In"><wsdl:part name="body" element="tns:${name}Request"/></wsdl:message>
  <wsdl:message name="${name}Out"><wsdl:part name="body" element="tns:${name}Response"/></wsdl:message>`,
)}
  <wsdl:portType name="Catalog">
${each(
  (name, doc) => `    <wsdl:operation name="${name}">
      <wsdl:documentation>${doc}</wsdl:documentation>
      <wsdl:input message="tns:${name}In"/>
      <wsdl:output message="tns:${name}Out"/>
    </wsdl:operation>`,
)}
  </wsdl:portType>
${binding("Soap11", "soap")}
${binding("Soap12", "soap12")}
  <wsdl:service name="CatalogService">
    <wsdl:documentation>Catalogue de démonstration</wsdl:documentation>
    <wsdl:port name="CatalogPort" binding="tns:CatalogSoap11"><soap:address location="${base}/soap"/></wsdl:port>
    <wsdl:port name="CatalogPort12" binding="tns:CatalogSoap12"><soap12:address location="${base}/soap"/></wsdl:port>
  </wsdl:service>
</wsdl:definitions>
`;
}

const unescape = (text) =>
  text
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&amp;", "&");
/** Texte du premier élément `name`, préfixe ignoré ; `undefined` s'il est absent. */
function field(xml, name) {
  const found = new RegExp(`<(?:[\\w.-]+:)?${name}(?:\\s[^>]*)?>([^<]*)<`).exec(xml);
  return found ? unescape(found[1].trim()) : undefined;
}

class Fault extends Error {
  constructor(code, reason, detail = "") {
    super(reason);
    this.code = code;
    this.detail = detail;
  }
}

const productXml = ({ id, name, price }) =>
  `<c:product><c:id>${id}</c:id><c:name>${name}</c:name><c:price>${price}</c:price></c:product>`;

function authenticate(xml) {
  const expected = () => {
    const nonce = Buffer.from(field(xml, "Nonce") ?? "", "base64");
    const hash = createHash("sha1")
      .update(nonce)
      .update(field(xml, "Created") ?? "");
    return hash.update(USER.password).digest("base64");
  };
  const digest = /#PasswordDigest"/.test(xml);
  const password = field(xml, "Password");
  const accepted = digest ? expected() : USER.password;
  if (field(xml, "Username") !== USER.name || password !== accepted) {
    throw new Fault(
      "Client",
      "Authentification refusée",
      "<c:error>FailedAuthentication</c:error>",
    );
  }
}

function list(ctx, xml) {
  const total = ctx.state.config.productCount;
  const size = Number(field(xml, "pageSize") ?? 10);
  const token = field(xml, "token");
  const first = token
    ? Number(token.replace("t:", ""))
    : (Number(field(xml, "page") ?? 1) - 1) * size;
  const end = Math.min(first + size, total);
  const items = [];
  for (let id = first + 1; id <= end; id++) items.push(productXml(product(id)));
  const next = end < total ? `<c:nextToken>t:${end}</c:nextToken>` : "";
  return `${items.join("")}${next}<c:total>${total}</c:total>`;
}

/** Contenu de la réponse ; `photo` : pièce jointe. */
function answer(ctx, operation, xml, parts) {
  switch (operation) {
    case "GetProduct": {
      const id = Number(field(xml, "id"));
      if (!(id > 0 && id <= ctx.state.config.productCount)) {
        throw new Fault("Client", `Produit ${id} inconnu`, `<c:error>${id}</c:error>`);
      }
      return { body: productXml(product(id)) };
    }
    case "ListProducts":
      return { body: list(ctx, xml) };
    case "CreateOrder": {
      const lines = xml.match(/<(?:[\w.-]+:)?line\s/g)?.length ?? 0;
      if (lines === 0) throw new Fault("Client", "Commande vide");
      return { body: `<c:orderId>ORD-${lines}</c:orderId><c:lines>${lines}</c:lines>` };
    }
    case "GetAccount":
      authenticate(xml);
      return { body: `<c:user>${USER.name}</c:user>` };
    case "GetPhoto":
      return {
        photo: PHOTO,
        body: '<c:photo><xop:Include xmlns:xop="http://www.w3.org/2004/08/xop/include" href="cid:photo@catalog"/></c:photo>',
      };
    case "SendPhoto": {
      const cid = /href="cid:([^"]+)"/.exec(xml)?.[1] ?? /cid:([^<\s]+)</.exec(xml)?.[1];
      const part = parts.find((p) => p.headers["content-id"] === `<${cid}>`);
      const bytes = part ? part.data : Buffer.from(field(xml, "photo") ?? "", "base64");
      const hash = createHash("sha256").update(bytes).digest("hex");
      return { body: `<c:sha256>${hash}</c:sha256><c:mtom>${/xop:Include/.test(xml)}</c:mtom>` };
    }
    default:
      throw new Fault("Client", `Opération inconnue : ${operation}`);
  }
}

function envelope(version, content) {
  return `<?xml version="1.0" encoding="UTF-8"?>\n<s:Envelope xmlns:s="${ENVELOPES[version]}" xmlns:c="${NS}"><s:Body>${content}</s:Body></s:Envelope>`;
}

function faultXml(version, { code, message, detail }) {
  if (version === "1.1") {
    const extra = detail ? `<detail>${detail}</detail>` : "";
    return `<s:Fault><faultcode>s:${code}</faultcode><faultstring>${message}</faultstring>${extra}</s:Fault>`;
  }
  const value = code === "Client" ? "Sender" : "Receiver";
  const extra = detail ? `<s:Detail>${detail}</s:Detail>` : "";
  return `<s:Fault><s:Code><s:Value>s:${value}</s:Value></s:Code><s:Reason><s:Text xml:lang="fr">${message}</s:Text></s:Reason>${extra}</s:Fault>`;
}

function reply(ctx) {
  const type = ctx.req.headers["content-type"] ?? "";
  let xml = ctx.body.toString("utf8");
  let parts = [];
  if (/^multipart\/related/i.test(type)) {
    const boundary = /boundary="?([^";]+)"?/i.exec(type)?.[1];
    parts = boundary ? parseMultipart(ctx.body, boundary) : [];
    xml = parts[0]?.data.toString("utf8") ?? "";
  }
  const version = Object.keys(ENVELOPES).find((v) => xml.includes(ENVELOPES[v]));
  if (!version) throw new HttpError(415, "unsupported-media-type", "enveloppe SOAP attendue");
  const kind = version === "1.1" ? "text/xml" : "application/soap+xml";
  const send = (status, contentType, body) =>
    ctx.res
      .writeHead(status, { "content-type": contentType, "content-length": Buffer.byteLength(body) })
      .end(body);
  try {
    // WS-Security avancé : signature, SAML, puis déchiffrement du Body.
    try {
      xml = secureRequest(xml, {
        recipient: `http://${ctx.req.headers.host}${ctx.url.pathname}`,
      });
    } catch (error) {
      throw new Fault(
        "Client",
        `Sécurité WS-Security refusée : ${error.message}`,
        "<c:error>InvalidSecurity</c:error>",
      );
    }
    const operation = /Body[^>]*>\s*<(?:[\w.-]+:)?(\w+?)Request[\s/>]/.exec(xml)?.[1] ?? "?";
    const { body, photo } = answer(ctx, operation, xml, parts);
    let text = envelope(version, `<c:${operation}Response>${body}</c:${operation}Response>`);
    if (ctx.url.searchParams.get("invalid") === "1") {
      text = text.replace(/(<c:id>)[^<]*(<\/c:id>)/, "$1pas-un-entier$2");
    }
    if (!photo) return send(200, `${kind}; charset=utf-8`, text);
    const part = (id, contentType, bytes) =>
      Buffer.concat([
        Buffer.from(
          `--mtom\r\nContent-Type: ${contentType}\r\nContent-Transfer-Encoding: binary\r\nContent-ID: <${id}>\r\n\r\n`,
        ),
        Buffer.from(bytes),
        Buffer.from("\r\n"),
      ]);
    return send(
      200,
      `multipart/related; type="application/xop+xml"; start="<root@catalog>"; start-info="${kind}"; boundary="mtom"`,
      Buffer.concat([
        part("root@catalog", `application/xop+xml; charset=UTF-8; type="${kind}"`, text),
        part("photo@catalog", "image/png", photo),
        Buffer.from("--mtom--\r\n"),
      ]),
    );
  } catch (error) {
    if (!(error instanceof Fault)) throw error;
    // `?fault=200` : certains serveurs renvoient leurs Faults avec un statut 200.
    const status = ctx.url.searchParams.get("fault") === "200" ? 200 : 500;
    return send(status, `${kind}; charset=utf-8`, envelope(version, faultXml(version, error)));
  }
}

export function soapRoutes(router) {
  router
    .add("GET", "/soap", "WSDL du catalogue (?wsdl) et son schéma (?xsd=types)", (ctx) => {
      const text = ctx.url.searchParams.has("xsd") ? XSD : wsdl(`http://${ctx.req.headers.host}`);
      ctx.res
        .writeHead(200, {
          "content-type": "text/xml; charset=utf-8",
          "content-length": Buffer.byteLength(text),
        })
        .end(text);
    })
    .add("POST", "/soap", "Catalogue SOAP 1.1 et 1.2 : produits, commandes, Faults, MTOM", reply);
}
