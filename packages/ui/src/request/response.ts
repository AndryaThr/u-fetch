import type { CoreError, Event as RealtimeEvent, ExecEvent, ResponseMeta } from "../bindings";
import type { Language } from "../i18n";

/** Exemple affiché dans le champ JSONPath (hors JSX : le contrôle i18n ignore les .ts). */
export const JSONPATH_PLACEHOLDER = "$.items[*].name";

/** Octets d'une ligne du dump hexadécimal. */
export const HEX_ROW = 16;

/** Dump hexadécimal, 16 octets par ligne ; `base` : place du premier octet. */
export function hexDump(bytes: Uint8Array, base = 0): string {
  const lines: string[] = [];
  for (let offset = 0; offset < bytes.length; offset += 16) {
    const chunk = bytes.subarray(offset, offset + 16);
    let hex = "";
    let ascii = "";
    for (const byte of chunk) {
      hex += `${byte.toString(16).padStart(2, "0")} `;
      ascii += byte >= 0x20 && byte <= 0x7e ? String.fromCharCode(byte) : ".";
    }
    lines.push(`${(base + offset).toString(16).padStart(8, "0")}  ${hex.padEnd(48, " ")} ${ascii}`);
  }
  return lines.join("\n");
}

/** Événements d'un flux gardés à l'écran. */
export const MAX_EVENTS = 10_000;

/** Fin gardée d'un texte qui arrive encore, en caractères. */
const MAX_LIVE = 200_000;

/** Avancement d'une réception ; le débit est lissé. */
export interface Progress {
  down: number;
  up: number;
  total?: number;
  /** Octets par seconde. */
  rate?: number;
  /** Moment de la mesure, et de celle qui l'a précédée d'au moins une demi-seconde. */
  at: number;
  from: { at: number; down: number };
}

/** Gros fichier qui attend une décision (plan 82). */
export type LargeFile = Omit<Extract<ExecEvent, { event: "large" }>, "event">;

function progressed(
  last: Progress | undefined,
  { down, up, total }: { down: number | null; up: number | null; total?: number | null },
  at: number,
): Progress {
  const next = { down: down ?? 0, up: up ?? 0, total: total ?? undefined, at };
  if (!last) return { ...next, from: { at, down: next.down } };
  const { from } = last;
  const elapsed = at - from.at;
  if (elapsed < 500) return { ...next, rate: last.rate, from };
  const now = Math.max(0, ((next.down - from.down) * 1000) / elapsed);
  return {
    ...next,
    rate: last.rate === undefined ? now : last.rate * 0.6 + now * 0.4,
    from: { at, down: next.down },
  };
}

/** État affiché du dernier envoi d'un onglet de requête. */
export interface ResponseViewState {
  phase: "idle" | "sending" | "done" | "failed" | "cancelled";
  meta?: ResponseMeta;
  error?: CoreError;
  /** Réponse `text/event-stream` : ses événements, au fil de l'eau. */
  events?: readonly RealtimeEvent[];
  /** Réponse d'un modèle : texte reçu jusqu'ici (plan 50). */
  text?: string;
  progress?: Progress;
  /** La réception attend une réponse avant ce gros fichier. */
  large?: LargeFile;
  /** Fin d'un texte de longueur inconnue, pendant qu'il arrive. */
  live?: string;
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
export function reduceResponse(
  state: ResponseViewState,
  event: ExecEvent,
  now = performance.now(),
): ResponseViewState {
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
      return { ...state, progress: progressed(state.progress, event, now) };
    case "large": {
      const { event: _, ...large } = event;
      return { ...state, large };
    }
    case "text":
      return { ...state, live: ((state.live ?? "") + event.text).slice(-MAX_LIVE) };
    case "done":
      return {
        ...state,
        phase: "done",
        meta: event.meta,
        progress: undefined,
        large: undefined,
        live: undefined,
      };
    case "failed":
      return {
        ...state,
        phase: "failed",
        error: event.error,
        progress: undefined,
        large: undefined,
      };
    case "cancelled":
      return { ...state, phase: "cancelled", progress: undefined, large: undefined };
  }
}

/** Chemin (`readBody`) d'une fenêtre de lignes d'une vue préparée par `responseLines`. */
export function linesPath(execId: number, start: number, count: number, view: string): string {
  const query = new URLSearchParams({ start: String(start), count: String(count), view });
  return `/lines/${execId}?${query.toString()}`;
}

/** Chemin (`readBody`) du body d'une réponse, désignée par son identifiant connu du cœur. */
export function bodyPath(execId: number, offset = 0, len?: number): string {
  const query = new URLSearchParams();
  if (offset > 0) query.set("offset", String(offset));
  if (len !== undefined) query.set("len", String(len));
  const suffix = query.toString();
  return `/body/${execId}${suffix ? `?${suffix}` : ""}`;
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
