import { badRequest, prng } from "./http.js";
import { seedNotes } from "./routes/notes.js";

export const MAX_LOG_ENTRIES = 10_000;
export const LOG_BODY_BYTES = 64 * 1024;
const SEED = 0x75667463; // « uftc »

export const DEFAULT_CONFIG = Object.freeze({
  tokenTtlMs: 3_600_000,
  productCount: 1234,
  latencyMs: 0,
  failRate: 0,
  rateLimit: null,
  cors: false,
});

const isInt = (v) => Number.isInteger(v);

/** Valide une clé de configuration ; lève un 400 explicite sinon. */
const VALIDATORS = {
  tokenTtlMs: (v) => isInt(v) && v >= 1000 && v <= 86_400_000,
  productCount: (v) => isInt(v) && v >= 1 && v <= 2_000_000,
  latencyMs: (v) => isInt(v) && v >= 0 && v <= 60_000,
  cors: (v) => typeof v === "boolean",
  failRate: (v) => typeof v === "number" && v >= 0 && v <= 1,
  rateLimit: (v) =>
    v === null ||
    (typeof v === "object" &&
      Object.keys(v).every((k) => k === "requests" || k === "windowMs") &&
      isInt(v.requests) &&
      v.requests >= 1 &&
      isInt(v.windowMs) &&
      v.windowMs >= 1),
};

export function validateConfigPatch(patch) {
  if (patch === null || typeof patch !== "object" || Array.isArray(patch)) {
    throw badRequest("la configuration doit être un objet JSON");
  }
  for (const [key, value] of Object.entries(patch)) {
    const valid = VALIDATORS[key];
    if (!valid) throw badRequest(`clé de configuration inconnue : ${key}`);
    if (!valid(value)) throw badRequest(`valeur invalide pour ${key}`);
  }
  return patch;
}

/** Configuration initiale : valeurs par défaut + variables d'environnement. */
export function configFromEnv(env) {
  const patch = {};
  const read = (name, key, parse = Number) => {
    if (env[name] !== undefined) patch[key] = parse(env[name]);
  };
  read("TOKEN_TTL_MS", "tokenTtlMs");
  read("PRODUCT_COUNT", "productCount");
  read("LATENCY_MS", "latencyMs");
  read("FAIL_RATE", "failRate");
  read("RATE_LIMIT", "rateLimit", JSON.parse);
  read("CORS", "cors", (value) => value === "1");
  return { ...DEFAULT_CONFIG, ...validateConfigPatch(patch) };
}

/** État mutable du serveur : configuration, journal, pannes, limite de débit. */
export class State {
  constructor(initialConfig) {
    this.initialConfig = { ...initialConfig };
    this.reset();
  }

  reset() {
    this.config = { ...this.initialConfig };
    this.random = prng(SEED);
    this.log = [];
    this.seq = 0;
    this.faults = [];
    this.faultSeq = 0;
    this.rateWindow = { start: 0, count: 0 };
    // Requêtes hors admin en cours et maximum observé (plan 58).
    this.inflight = 0;
    this.inflightMax = 0;
    this.tokens = new Map();
    this.notes = seedNotes();
    this.nextNoteId = this.notes.size + 1;
    this.tokenSeq = 0;
    this.oauthSeq = 0;
    this.oauthCodes = new Map();
    this.oauthRefresh = new Map();
    this.oauthDevices = new Map();
    this.proxyLog = [];
    // Retouches de `/openapi.json` (plan 53) : `méthode chemin` → opération, ou null.
    this.openapi = new Map();
    // Tâches longues de `/jobs` (plan 32).
    this.jobs = new Map();
    // Catalogue modifiable des produits (plan 26) : surcharges du catalogue
    // déterministe de secours, suppressions et prochains identifiants.
    this.products = new Map();
    this.deletedProducts = new Set();
    this.nextProductId = (this.config.productCount ?? 1234) + 1;
  }

  patchConfig(patch) {
    Object.assign(this.config, validateConfigPatch(patch));
    this.rateWindow = { start: 0, count: 0 };
  }

  /** Une requête (hors admin) entre dans le serveur. */
  enter() {
    this.inflight += 1;
    if (this.inflight > this.inflightMax) this.inflightMax = this.inflight;
  }

  /** Elle en sort, terminée ou abandonnée. */
  leave() {
    this.inflight = Math.max(0, this.inflight - 1);
  }

  record(entry) {
    entry.seq = ++this.seq;
    this.log.push(entry);
    if (this.log.length > MAX_LOG_ENTRIES) this.log.shift();
    return entry;
  }

  /** Fenêtre fixe : renvoie le délai d'attente en ms si la limite est atteinte. */
  rateLimited(now) {
    const limit = this.config.rateLimit;
    if (!limit) return 0;
    const w = this.rateWindow;
    if (now - w.start >= limit.windowMs) {
      w.start = now;
      w.count = 0;
    }
    w.count++;
    return w.count > limit.requests ? limit.windowMs - (now - w.start) : 0;
  }
}
