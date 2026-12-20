import { brotliCompressSync, deflateSync, gzipSync } from "node:zlib";

const JSON_BODY = JSON.stringify({ encoding: "test", ok: true, items: [1, 2, 3] });
const HTML_BODY =
  "<!doctype html><html><head><title>u-fetch</title></head><body><h1>Bonjour</h1><script>window.__TAURI__ = { dangerous: true };</script></body></html>";
const XML_BODY = '<?xml version="1.0"?><catalogue><produit id="1">Chaise</produit></catalogue>';
const PNG_1X1 = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
  "base64",
);
const PDF_BODY =
  "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[]/Count 0>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";

/** Routes de contenu : encodages HTTP, HTML, XML, image et PDF (plan 17). */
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
  router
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
    .add("GET", "/pdf", "PDF minimal", (ctx) => {
      const body = Buffer.from(PDF_BODY);
      ctx.res
        .writeHead(200, { "content-type": "application/pdf", "content-length": body.length })
        .end(body);
    });
}
