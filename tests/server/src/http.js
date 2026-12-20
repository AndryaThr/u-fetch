/** Réponse JSON. */
export function sendJson(res, status, value, headers = {}) {
  const body = JSON.stringify(value, null, 2) + "\n";
  res.writeHead(status, {
    "content-type": "application/json; charset=utf-8",
    "content-length": Buffer.byteLength(body),
    ...headers,
  });
  res.end(body);
}

/** Erreur explicite : `{ error: { code, message } }`. Jamais de 500 pour une entrée invalide. */
export function sendError(res, status, code, message, headers = {}) {
  sendJson(res, status, { error: { code, message } }, headers);
}

/** Erreur levée par un handler : convertie en réponse par le serveur. */
export class HttpError extends Error {
  constructor(status, code, message) {
    super(message);
    this.status = status;
    this.code = code;
  }
}

export const badRequest = (message) => new HttpError(400, "bad-request", message);

/** Entier dans [min, max], sinon 400. */
export function intParam(name, raw, min, max) {
  if (raw === undefined || raw === null || !/^-?\d+$/.test(String(raw))) {
    throw badRequest(`${name} doit être un entier`);
  }
  const value = Number(raw);
  if (value < min || value > max) {
    throw badRequest(`${name} doit être compris entre ${min} et ${max}`);
  }
  return value;
}

/** Générateur pseudo-aléatoire déterministe (mulberry32) : même graine, même suite. */
export function prng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Écrit un morceau en respectant la contre-pression ; `false` si le client est parti. */
export function write(res, chunk) {
  if (res.destroyed) return Promise.resolve(false);
  if (res.write(chunk)) return Promise.resolve(true);
  return new Promise((resolve) => {
    const done = (ok) => {
      res.off("drain", onDrain);
      res.off("close", onClose);
      resolve(ok);
    };
    const onDrain = () => done(true);
    const onClose = () => done(false);
    res.once("drain", onDrain);
    res.once("close", onClose);
  });
}

export const sleep = (ms, signal) =>
  new Promise((resolve) => {
    const timer = setTimeout(resolve, ms);
    signal?.addEventListener("abort", () => {
      clearTimeout(timer);
      resolve();
    });
  });
