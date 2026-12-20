import { createHash } from "node:crypto";

const sha256 = (buffer) => createHash("sha256").update(buffer).digest("hex");

/** Taille et empreinte d'un morceau de body. */
export const digest = (buffer) => ({ size: buffer.length, sha256: sha256(buffer) });

/** Valeur d'un paramètre d'en-tête (`boundary=…`, `name="…"`). */
function param(header, name) {
  const match = new RegExp(`(?:^|;)\\s*${name}=(?:"([^"]*)"|([^;]*))`, "i").exec(header);
  return match ? (match[1] ?? match[2].trim()) : undefined;
}

/** Découpe un body multipart ; chaque partie : en-têtes (minuscules) et contenu. */
export function parseMultipart(body, boundary) {
  const delimiter = Buffer.from(`--${boundary}`);
  const parts = [];
  let start = body.indexOf(delimiter);
  if (start < 0) return parts;
  for (;;) {
    start += delimiter.length;
    if (body.subarray(start, start + 2).toString() === "--") break;
    start += 2; // CRLF
    const end = body.indexOf(delimiter, start);
    if (end < 0) break;
    const part = body.subarray(start, end - 2); // CRLF avant le délimiteur
    const split = part.indexOf("\r\n\r\n");
    const headers = {};
    for (const line of part.subarray(0, split).toString("utf8").split("\r\n")) {
      const i = line.indexOf(":");
      if (i > 0) headers[line.slice(0, i).trim().toLowerCase()] = line.slice(i + 1).trim();
    }
    parts.push({ headers, data: part.subarray(split + 4) });
    start = end;
  }
  return parts;
}

/**
 * Résumé du body selon son Content-Type : JSON analysé, champs urlencoded, parties
 * multipart (taille + SHA-256 de chacune), sinon taille + SHA-256 du tout.
 */
export function describeContent(contentType = "", body) {
  if (body.length === 0) return null;
  const type = contentType.split(";")[0].trim().toLowerCase();
  if (type === "application/json" || type.endsWith("+json")) {
    try {
      return { kind: "json", json: JSON.parse(body.toString("utf8")), ...digest(body) };
    } catch {
      return { kind: "invalid-json", ...digest(body) };
    }
  }
  if (type === "application/x-www-form-urlencoded") {
    const fields = [...new URLSearchParams(body.toString("utf8"))].map(([name, value]) => ({
      name,
      value,
    }));
    return { kind: "urlencoded", fields, ...digest(body) };
  }
  if (type === "multipart/form-data") {
    const boundary = param(contentType, "boundary");
    const parts = boundary ? parseMultipart(body, boundary) : [];
    const fields = parts.map(({ headers, data }) => {
      const disposition = headers["content-disposition"] ?? "";
      const field = { name: param(disposition, "name") ?? "", ...digest(data) };
      const filename = param(disposition, "filename");
      if (filename !== undefined) field.filename = filename;
      if (headers["content-type"]) field.contentType = headers["content-type"];
      if (filename === undefined) field.value = data.toString("utf8");
      return field;
    });
    return { kind: "multipart", fields, ...digest(body) };
  }
  return { kind: "raw", ...digest(body) };
}
