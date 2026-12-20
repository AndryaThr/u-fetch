import { HttpError } from "./http.js";

export const MAX_BODY_BYTES = 50 * 1024 * 1024;

/** Lit le body entier ; au-delà de `limit` octets, 413 explicite. */
export function readBody(req, limit = MAX_BODY_BYTES) {
  return new Promise((resolve, reject) => {
    const declared = Number(req.headers["content-length"]);
    if (declared > limit) {
      reject(tooLarge(limit));
      req.resume();
      return;
    }
    const chunks = [];
    let size = 0;
    req.on("data", (chunk) => {
      size += chunk.length;
      if (size > limit) {
        reject(tooLarge(limit));
        req.removeAllListeners("data");
        req.resume();
        return;
      }
      chunks.push(chunk);
    });
    req.on("end", () => resolve(Buffer.concat(chunks)));
    req.on("error", reject);
  });
}

const tooLarge = (limit) =>
  new HttpError(413, "payload-too-large", `body limité à ${limit} octets`);

/** Body en texte s'il est de l'UTF-8 valide, sinon en base64. */
export function describeBody(buffer) {
  if (buffer.length === 0) return { body: "", bodyEncoding: "utf8" };
  const text = new TextDecoder("utf-8", { fatal: false }).decode(buffer);
  if (!text.includes("\uFFFD")) return { body: text, bodyEncoding: "utf8" };
  return { body: buffer.toString("base64"), bodyEncoding: "base64" };
}
