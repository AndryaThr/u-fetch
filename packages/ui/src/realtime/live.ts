import type {
  ArchivedSession,
  CoreError,
  Event as RealtimeEvent,
  Handshake,
  LiveUpdate,
  ScriptReport,
  SessionState,
} from "../bindings";
import { createSignal, type Accessor } from "../reactive";
import type { Transport } from "../transport";
import { MAX_EVENTS } from "../request/response";
import type { Outgoing, RealtimeDraft } from "./model";

const ARCHIVE_PAGE = 5_000;

export interface Totals {
  sent: number;
  received: number;
  bytes: number;
}

export interface LiveState {
  phase: "idle" | SessionState;
  attempt: number;
  handshake?: Handshake;
  error?: CoreError;
  events: readonly RealtimeEvent[];
  totals: Totals;
  reports: readonly ScriptReport[];
  /** Session archivée affichée à la place de la session en cours. */
  archived?: ArchivedSession;
}

export interface LiveStore {
  state: Accessor<LiveState>;
  open(path: string, draft: RealtimeDraft, replay?: number): void;
  send(message: Outgoing): void;
  /** Ferme ; un autre code que 1000 coupe un client MQTT sans prévenir le broker. */
  stop(code?: number): void;
  clear(): void;
  /** Montre une session de l'archive. */
  show(session: ArchivedSession): void;
  /** Fin de vie : l'onglet est fermé. */
  close(): void;
}

const NONE: Totals = { sent: 0, received: 0, bytes: 0 };
const initial = (): LiveState => ({
  phase: "idle",
  attempt: 0,
  events: [],
  totals: NONE,
  reports: [],
});

export function isOpen(phase: LiveState["phase"]) {
  return phase === "connecting" || phase === "open" || phase === "reconnecting";
}

function count(totals: Totals, events: readonly RealtimeEvent[]): Totals {
  const next = { ...totals };
  for (const event of events) {
    if (event.direction === "system") continue;
    next[event.direction] += 1;
    next.bytes += event.size;
  }
  return next;
}

/** Nouvel état après une nouvelle du cœur. */
export function reduceLive(state: LiveState, update: LiveUpdate): LiveState {
  switch (update.event) {
    case "state":
      return {
        ...state,
        phase: update.state,
        attempt: update.attempt,
        handshake: update.handshake ?? state.handshake,
        error: update.error ?? (update.state === "open" ? undefined : state.error),
      };
    case "events":
      return {
        ...state,
        events: [...state.events, ...update.events].slice(-MAX_EVENTS),
        totals: count(state.totals, update.events),
      };
    case "script":
      return { ...state, reports: [...state.reports, update.report].slice(-200) };
  }
}

/** Session d'un fichier temps réel ; elle survit au changement d'onglet. */
export function createLive(transport: Transport, collectionId: string): LiveStore {
  const [state, setState] = createSignal<LiveState>(initial());
  let current: { id?: number; stopped: boolean } | undefined;

  const stop = (code = 1000) => {
    if (!current) return;
    current.stopped = true;
    if (current.id !== undefined) transport.realtimeClose(current.id, code, "").catch(() => {});
  };
  return {
    state,
    open(path, draft, replay) {
      stop();
      const run: { id?: number; stopped: boolean } = { stopped: false };
      current = run;
      setState({ ...initial(), phase: "connecting" });
      transport
        .realtimeOpen(collectionId, path, draft as never, replay ?? null, (update) => {
          if (current === run) setState((s) => reduceLive(s, update));
        })
        .then((id) => {
          run.id = id;
          // Arrêtée avant que l'identifiant soit connu.
          if (run.stopped) transport.realtimeClose(id, 1000, "").catch(() => {});
        })
        .catch((error: CoreError) => {
          if (current === run) setState((s) => ({ ...s, phase: "failed", error }));
        });
    },
    send({ kind, value }) {
      if (current?.id === undefined) return;
      transport
        .realtimeSend(current.id, { kind, value: (value ?? null) as never })
        .then(() => setState((s) => ({ ...s, error: undefined })))
        .catch((error: CoreError) => setState((s) => ({ ...s, error })));
    },
    stop,
    clear: () => setState((s) => ({ ...s, events: [], totals: NONE, reports: [] })),
    show(session) {
      stop();
      const run = { stopped: false };
      current = run;
      setState({ ...initial(), phase: "closed", archived: session });
      const page = async (after: number): Promise<void> => {
        const events = await transport.realtimeEvents(
          collectionId,
          session.id ?? 0,
          after,
          ARCHIVE_PAGE,
        );
        if (current !== run) return;
        setState((s) => reduceLive(s, { event: "events", events }));
        const last = events.at(-1);
        if (last && events.length === ARCHIVE_PAGE) await page(last.seq);
      };
      page(0).catch((error: CoreError) => {
        if (current === run) setState((s) => ({ ...s, error }));
      });
    },
    close: () => stop(),
  };
}

/** Débit reçu sur les dix dernières secondes, et latence moyenne des réponses. */
export function rates(events: readonly RealtimeEvent[]) {
  const last = events.at(-1)?.at ?? 0;
  let messages = 0;
  let bytes = 0;
  let latency = 0;
  let replies = 0;
  let first = last;
  for (let i = events.length - 1; i >= 0; i -= 1) {
    const event = events[i]!;
    const at = event.at ?? 0;
    if (last - at <= 10_000 && event.direction !== "system") {
      messages += 1;
      bytes += event.size;
      first = at;
    }
    if (typeof event.latencyMs === "number") {
      latency += event.latencyMs;
      replies += 1;
    }
  }
  const seconds = Math.max(1, (last - first) / 1000);
  return {
    messages: messages / seconds,
    bytes: bytes / seconds,
    latency: replies ? latency / replies : undefined,
  };
}

export interface Filter {
  direction: "all" | RealtimeEvent["direction"];
  kind: string;
  query: string;
  regex: boolean;
}

/** Vrai si un topic répond à un filtre MQTT : `+` vaut un niveau, `#` tous les suivants. */
function topicMatches(filter: string, topic: string): boolean {
  const levels = topic.split("/");
  const wanted = filter.split("/");
  const rest = wanted.indexOf("#");
  if (rest < 0 ? levels.length !== wanted.length : levels.length < rest) return false;
  return wanted
    .slice(0, rest < 0 ? undefined : rest)
    .every((level, i) => level === "+" || level === levels[i]);
}

/** Messages retenus ; une expression régulière invalide ne retient rien. */
export function filterEvents(events: readonly RealtimeEvent[], filter: Filter) {
  const { direction, kind, query, regex } = filter;
  let matches: (text: string) => boolean = () => true;
  let named: (name: string) => boolean = () => false;
  if (query && regex) {
    try {
      const pattern = new RegExp(query, "iu");
      matches = (text) => pattern.test(text);
    } catch {
      return [];
    }
  } else if (query) {
    const wanted = query.toLowerCase();
    matches = (text) => text.toLowerCase().includes(wanted);
    // `sensors/+/temp`, `alerts/#` : filtre de topics, comme un abonnement MQTT.
    if (/(^|\/)[+#](\/|$)/.test(query)) named = (name) => topicMatches(query, name);
  }
  if (direction === "all" && !kind && !query) return events;
  return events.filter(
    (event) =>
      (direction === "all" || event.direction === direction) &&
      (!kind || (event.name ?? event.kind) === kind) &&
      (!query || matches(event.name ?? "") || named(event.name ?? "") || matches(event.text)),
  );
}

/** Texte assemblé des fragments d'un flux : valeurs de `path` mises bout à bout. */
export function assemble(events: readonly RealtimeEvent[], path: string): string {
  const keys = path
    .replace(/^\$\.?/, "")
    .split(/[.[\]'"]+/)
    .filter(Boolean);
  let out = "";
  for (const event of events) {
    if (event.direction !== "received") continue;
    try {
      let at: unknown = JSON.parse(event.text);
      for (const key of keys) at = (at as Record<string, unknown> | null | undefined)?.[key];
      if (typeof at === "string" || typeof at === "number") out += String(at);
    } catch {
      // Pas du JSON (`[DONE]`) : hors du texte.
    }
  }
  return out;
}
