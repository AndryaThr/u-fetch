import type { CoreError, Event as RealtimeEvent, ExecEvent, ResponseMeta } from "../bindings";
import type { Language } from "../i18n";

/** Exemple affiché dans le champ JSONPath (hors JSX : le contrôle i18n ignore les .ts). */
export const JSONPATH_PLACEHOLDER = "$.items[*].name";

/** Dump hexadécimal, 16 octets par ligne. */
export function hexDump(bytes: Uint8Array): string {
  const lines: string[] = [];
  for (let offset = 0; offset < bytes.length; offset += 16) {
    const chunk = bytes.subarray(offset, offset + 16);
    let hex = "";
    let ascii = "";
    for (const byte of chunk) {
      hex += `${byte.toString(16).padStart(2, "0")} `;
      ascii += byte >= 0x20 && byte <= 0x7e ? String.fromCharCode(byte) : ".";
    }
    lines.push(`${offset.toString(16).padStart(8, "0")}  ${hex.padEnd(48, " ")} ${ascii}`);
  }
  return lines.join("\n");
}

/** Événements d'un flux gardés à l'écran. */
export const MAX_EVENTS = 10_000;

/** État affiché du dernier envoi d'un onglet de requête. */
export interface ResponseViewState {
  phase: "idle" | "sending" | "done" | "failed" | "cancelled";
  meta?: ResponseMeta;
  error?: CoreError;
  /** Réponse `text/event-stream` : ses événements, au fil de l'eau. */
  events?: readonly RealtimeEvent[];
  /** Réponse d'un modèle : texte reçu jusqu'ici (plan 50). */
  text?: string;
  progress?: { down: number; up: number };
  stages: {
    dns?: number;
    connected?: number;
    tls?: number;
    status?: number;
    version?: string;
  };
}

export function initialResponse(): ResponseViewState {
  return { phase: "idle", stages: {} };
}

/** Réduit un événement du moteur en nouvel état (le dernier événement terminal gagne). */
export function reduceResponse(state: ResponseViewState, event: ExecEvent): ResponseViewState {
  switch (event.event) {
    case "dns":
      return { ...state, stages: { ...state.stages, dns: event.ms ?? undefined } };
    case "connected":
      return { ...state, stages: { ...state.stages, connected: event.ms ?? undefined } };
    case "tls":
      return { ...state, stages: { ...state.stages, tls: event.ms ?? undefined } };
    case "headers":
      return {
        ...state,
        stages: { ...state.stages, status: event.status, version: event.version },
      };
    case "stream":
      return {
        ...state,
        events: [...(state.events ?? []), ...event.events].slice(-MAX_EVENTS),
        text: event.text ? (state.text ?? "") + event.text : state.text,
      };
    case "progress":
      return { ...state, progress: { down: event.down ?? 0, up: event.up ?? 0 } };
    case "done":
      return { ...state, phase: "done", meta: event.meta, progress: undefined };
    case "failed":
      return { ...state, phase: "failed", error: event.error, progress: undefined };
    case "cancelled":
      return { ...state, phase: "cancelled", progress: undefined };
  }
}

/** Base des URL `uf://`. */
function ufBase(): string {
  // WebView2 sert les schémas custom via http://<schéma>.localhost ; construit sans
  // littéral `http://`, le contrôle hors ligne interdisant toute URL externe dans le bundle.
  const windows = typeof navigator !== "undefined" && navigator.userAgent.includes("Windows");
  return `${windows ? "http" : "uf"}://${windows ? "uf.localhost" : "localhost"}`;
}

/** URL `uf://` d'une fenêtre de lignes d'une vue préparée par `responseLines`. */
export function linesUrl(execId: number, start: number, count: number, pretty: boolean): string {
  const query = new URLSearchParams({
    start: String(start),
    count: String(count),
    pretty: pretty ? "1" : "0",
  });
  return `${ufBase()}/lines/${execId}?${query.toString()}`;
}

/** URL `uf://` du body d'une réponse (identifiant connu du cœur, jamais un chemin). */
export function bodyUrl(execId: number, offset = 0, len?: number): string {
  const base = ufBase();
  const query = new URLSearchParams();
  if (offset > 0) query.set("offset", String(offset));
  if (len !== undefined) query.set("len", String(len));
  const suffix = query.toString();
  return `${base}/body/${execId}${suffix ? `?${suffix}` : ""}`;
}

/** Couleur d'un statut HTTP selon sa classe (`--uf-color-status-2xx`…). */
export function statusColor(status: number): string {
  const bucket = Math.floor(status / 100);
  if (bucket >= 1 && bucket <= 5) return `var(--uf-color-status-${bucket}xx)`;
  return "var(--uf-color-fg-muted)";
}

const number = (value: number, digits: number, language: Language) =>
  value.toLocaleString(language, { minimumFractionDigits: digits, maximumFractionDigits: digits });

/** Taille lisible, base 1024 : `2,57 ko` en français, `2.57 kB` ailleurs. */
export function formatSize(bytes: number, language: Language): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  const units = language === "fr" ? ["o", "ko", "Mo", "Go"] : ["B", "kB", "MB", "GB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit === 0 || value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${number(value, digits, language)} ${units[unit]}`;
}

/** Durée en millisecondes, lisible et stable. */
export function formatMs(ms: number, language: Language): string {
  if (!Number.isFinite(ms)) return "—";
  return `${number(ms, ms < 10 ? 1 : 0, language)} ms`;
}
