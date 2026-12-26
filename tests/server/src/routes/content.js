import { brotliCompressSync, deflateSync, gzipSync } from "node:zlib";

const JSON_BODY = JSON.stringify({ encoding: "test", ok: true, items: [1, 2, 3] });
const HTML_BODY =
  "<!doctype html><html><head><title>u-fetch</title></head><body><h1>Bonjour</h1><script>window.__TAURI__ = { dangerous: true };</script></body></html>";
const XML_BODY = '<?xml version="1.0"?><catalogue><produit id="1">Chaise</produit></catalogue>';
const PNG_1X1 = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
  "base64",
);
/** PDF de deux pages, un titre sur chacune. */
const PDF_BODY = (() => {
  const page = (n) => {
    const text = `0.15 0.39 0.92 rg 40 700 200 60 re f 1 g BT /F1 28 Tf 56 720 Td (u-fetch ${n}) Tj ET`;
    return [
      `<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</Font<</F1 3 0 R>>>>/Contents ${2 * n + 3} 0 R>>`,
      `<</Length ${text.length}>>stream\n${text}\nendstream`,
    ];
  };
  const objects = [
    "<</Type/Catalog/Pages 2 0 R>>",
    "<</Type/Pages/Kids[4 0 R 6 0 R]/Count 2>>",
    "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>",
    ...page(1),
    ...page(2),
  ];
  let out = "%PDF-1.4\n";
  const offsets = objects.map((object, i) => {
    const at = out.length;
    out += `${i + 1} 0 obj${object}endobj\n`;
    return `${String(at).padStart(10, "0")} 00000 n \n`;
  });
  const table = out.length;
  const size = objects.length + 1;
  return `${out}xref\n0 ${size}\n0000000000 65535 f \n${offsets.join("")}trailer<</Size ${size}/Root 1 0 R>>\nstartxref\n${table}\n%%EOF\n`;
})();

const CSV_BODY =
  'id,nom,prix,remarque\n1,Chaise,49.9,"solide, légère"\n2,Table,129,"dit ""la grande"""\n3,Lampe,19.5,\n';
const YAML_BODY =
  "catalogue:\n  - id: 1\n    nom: Chaise\n    prix: 49.9\n  - id: 2\n    nom: Table\n    prix: 129\n";
const NDJSON_BODY = [1, 2, 3].map((id) => `${JSON.stringify({ id, ok: true })}\n`).join("");
const SVG_BODY =
  '<svg xmlns="http://www.w3.org/2000/svg" width="240" height="120" viewBox="0 0 240 120"><rect width="240" height="120" rx="12" fill="#2563eb"/><text x="120" y="70" font-family="sans-serif" font-size="28" fill="#fff" text-anchor="middle">u-fetch</text></svg>';
const TABLE_BODY =
  "<!doctype html><html><head><title>Catalogue</title></head><body><table><thead><tr><th>Nom</th><th>Prix</th></tr></thead><tbody><tr><td>Chaise</td><td>49.90</td></tr><tr><td>Table</td><td>129.00</td></tr></tbody></table></body></html>";

/** Routes de contenu : encodages HTTP, HTML, XML, texte, image et PDF (plans 17 et 78). */
export function contentRoutes(router) {
  const encoded = (encoding, encode) => (ctx) => {
    const body = encode(Buffer.from(JSON_BODY));
    ctx.res
      .writeHead(200, {
        "content-type": "application/json; charset=utf-8",
        "content-encoding": encoding,
        "content-length": body.length,
        "x-uncompressed-size": Buffer.byteLength(JSON_BODY),
      })
      .end(body);
  };
  const fixed = (type, body, headers) => (ctx) => {
    const bytes = Buffer.from(body);
    ctx.res
      .writeHead(200, { "content-type": type, "content-length": bytes.length, ...headers })
      .end(bytes);
  };
  router
    .add(
      "GET",
      "/csv",
      "CSV avec guillemets et virgules",
      fixed("text/csv; charset=utf-8", CSV_BODY),
    )
    .add("GET", "/yaml", "YAML", fixed("application/yaml; charset=utf-8", YAML_BODY))
    .add("GET", "/ndjson", "Un objet JSON par ligne", fixed("application/x-ndjson", NDJSON_BODY))
    .add("GET", "/image/svg", "Image SVG", fixed("image/svg+xml", SVG_BODY))
    .add("GET", "/html/table", "Tableau HTML", fixed("text/html; charset=utf-8", TABLE_BODY))
    .add(
      "GET",
      "/latin1",
      "Texte accentué en ISO-8859-1",
      fixed("text/plain; charset=iso-8859-1", Buffer.from("Déjà vu, été, façade\n", "latin1")),
    )
    .add(
      "GET",
      "/download",
      "Fichier à enregistrer (Content-Disposition)",
      fixed("text/csv; charset=utf-8", CSV_BODY, {
        "content-disposition":
          "attachment; filename=\"catalogue-ete.csv\"; filename*=UTF-8''catalogue-%C3%A9t%C3%A9.csv",
      }),
    )
    .add("GET", "/gzip", "JSON compressé gzip", encoded("gzip", gzipSync))
    .add("GET", "/deflate", "JSON compressé deflate", encoded("deflate", deflateSync))
    .add("GET", "/brotli", "JSON compressé brotli", encoded("br", brotliCompressSync))
    .add("GET", "/html", "Page HTML avec script (aperçu isolé)", (ctx) => {
      ctx.res
        .writeHead(200, {
          "content-type": "text/html; charset=utf-8",
          "content-length": Buffer.byteLength(HTML_BODY),
        })
        .end(HTML_BODY);
    })
    .add("GET", "/xml", "XML simple", (ctx) => {
      ctx.res
        .writeHead(200, {
          "content-type": "application/xml; charset=utf-8",
          "content-length": Buffer.byteLength(XML_BODY),
        })
        .end(XML_BODY);
    })
    .add("GET", "/image/png", "PNG 1×1", (ctx) => {
      ctx.res
        .writeHead(200, { "content-type": "image/png", "content-length": PNG_1X1.length })
        .end(PNG_1X1);
    })
    .add("GET", "/pdf", "PDF de deux pages", (ctx) => {
      const body = Buffer.from(PDF_BODY);
      ctx.res
        .writeHead(200, { "content-type": "application/pdf", "content-length": body.length })
        .end(body);
    });
}
