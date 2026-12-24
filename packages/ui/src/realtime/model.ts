import type { KeyValueDraft } from "../request/model";

/** Protocoles qui s'ouvrent comme une session (plans 42 à 51). */
export type Protocol = "ws" | "sse" | "sio" | "graphql" | "grpc" | "mqtt" | "mcp";

/** Envoi composé dans l'éditeur, pour une session ouverte. */
export interface Outgoing {
  kind:
    | "message"
    | "emit"
    | "publish"
    | "call"
    | "subscribe"
    | "unsubscribe"
    | "ack"
    | "nack"
    | "ping"
    | "end";
  value?: unknown;
}

/** Message enregistré (`messages:`). */
export interface MessageDraft {
  name?: string;
  type?: "text" | "json" | "xml" | "binary";
  encoding?: "base64" | "hex";
  content?: string;
  src?: string;
  /** Destination et headers STOMP. */
  destination?: string;
  headers?: KeyValueDraft[];
}

/** Abonnement STOMP (`stomp.subscriptions`). */
export interface StompSubscriptionDraft {
  destination: string;
  ack?: "auto" | "client" | "client-individual";
  autoAck?: boolean;
}

/** STOMP sur WebSocket ; présent, même vide : la connexion le parle. */
export interface StompDraft {
  subscriptions?: StompSubscriptionDraft[];
  [key: string]: unknown;
}

/** Émission enregistrée (`emits:`). */
export interface EmitDraft {
  name?: string;
  event: string;
  args?: unknown[];
  ack?: boolean;
  ackTimeoutMs?: number;
}

/** Publication MQTT enregistrée (`publishes:`). */
export interface PublishDraft {
  name?: string;
  topic: string;
  qos?: number;
  retain?: boolean;
  payload?: string;
  properties?: {
    contentType?: string;
    responseTopic?: string;
    correlationData?: string;
    messageExpirySecs?: number;
    user?: KeyValueDraft[];
  };
}

/** Appel enregistré à un serveur MCP (`calls:`). */
export interface McpCallDraft {
  name: string;
  kind?: "tool" | "resource" | "prompt";
  target: string;
  /** Arguments en JSON. */
  arguments?: string;
}

/** Brouillon d'un fichier temps réel (même forme que le YAML, en JSON). */
export interface RealtimeDraft {
  format: number;
  id: string;
  name: string;
  url: string;
  method?: string;
  params?: KeyValueDraft[];
  pathParams?: KeyValueDraft[];
  headers?: KeyValueDraft[];
  messages?: MessageDraft[];
  stomp?: StompDraft;
  emits?: EmitDraft[];
  publishes?: PublishDraft[];
  calls?: McpCallDraft[];
  /** Serveur MCP lancé en stdio. */
  transport?: "stdio" | "http";
  command?: string;
  args?: string[];
  env?: KeyValueDraft[];
  onOpen?: { message?: string; emit?: string }[];
  scripts?: Record<string, unknown>;
  docs?: string;
  [key: string]: unknown;
}

/** Clés propres à un appel gRPC (plan 47) ; ses messages sont du JSON. */
export interface GrpcDraft {
  id: string;
  url: string;
  proto?: string;
  service: string;
  method: string;
  message?: string;
  messages?: string[];
  metadata?: KeyValueDraft[];
}

/** `text`, `number`, `boolean`, `list` (séparée par des virgules), `json`, ou les valeurs admises. */
export type FieldKind = "text" | "number" | "boolean" | "list" | "json" | readonly string[];

export interface FieldSpec {
  /** Chemin de la clé dans le fichier ; le libellé est `realtime-option-<chemin>`. */
  path: string;
  kind: FieldKind;
  /** Libellé déjà traduit ailleurs. */
  label?: string;
}

const network = (prefix: string): FieldSpec[] =>
  (
    [
      ["connectTimeoutMs", "number"],
      ["verifyTls", "boolean"],
      ["proxy", "text"],
    ] as const
  ).map(([name, kind]) => ({
    path: `${prefix}.${name}`,
    kind,
    label: `setting-requestDefaults-${name}`,
  }));

const session: FieldSpec[] = [
  { path: "settings.reconnect.enabled", kind: "boolean" },
  { path: "settings.reconnect.maxAttempts", kind: "number" },
  { path: "settings.reconnect.backoffMs", kind: "number" },
  { path: "settings.compression", kind: "boolean" },
  { path: "settings.maxMessageBytes", kind: "number" },
  { path: "settings.logSize", kind: "number" },
  ...network("settings"),
];

/** Options propres à chaque protocole ; celles de GraphQL sont avec sa requête. */
export const OPTIONS: Record<Protocol, readonly FieldSpec[]> = {
  ws: [
    { path: "subprotocols", kind: "list" },
    { path: "settings.pingIntervalMs", kind: "number" },
    ...session,
    { path: "correlation.jsonRpc", kind: "boolean" },
    { path: "correlation.request", kind: "text" },
    { path: "correlation.response", kind: "text" },
    { path: "correlation.timeoutMs", kind: "number" },
  ],
  sse: [
    { path: "sse.events", kind: "list" },
    { path: "sse.lastEventId", kind: "text" },
    { path: "sse.reconnect", kind: "boolean" },
    { path: "sse.showComments", kind: "boolean" },
    { path: "sse.assemble", kind: "text" },
    ...network("settings"),
  ],
  graphql: network("settings"),
  grpc: [
    { path: "settings.deadlineMs", kind: "number" },
    { path: "settings.tls", kind: "boolean" },
    { path: "settings.maxMessageBytes", kind: "number" },
    // Le proxy vient des réglages généraux : le format gRPC n'en a pas.
    ...network("settings").slice(0, 2),
  ],
  mqtt: [
    { path: "version", kind: ["3.1.1", "5"], label: "mqtt-option-version" },
    { path: "clientId", kind: "text", label: "mqtt-option-clientId" },
    { path: "username", kind: "text", label: "mqtt-option-username" },
    { path: "password", kind: "text", label: "mqtt-option-password" },
    { path: "keepAliveSecs", kind: "number", label: "mqtt-option-keepAliveSecs" },
    { path: "cleanSession", kind: "boolean", label: "mqtt-option-cleanSession" },
    { path: "will.topic", kind: "text", label: "mqtt-option-will-topic" },
    { path: "will.payload", kind: "text", label: "mqtt-option-will-payload" },
    { path: "will.qos", kind: ["0", "1", "2"], label: "mqtt-option-will-qos" },
    { path: "will.retain", kind: "boolean", label: "mqtt-option-will-retain" },
    ...session.filter(({ path }) => path !== "settings.compression"),
  ],
  mcp: [
    {
      path: "protocolVersion",
      kind: ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25", "2026-07-28"],
      label: "mcp-option-protocolVersion",
    },
    ...network("settings"),
  ],
  sio: [
    { path: "socketio.version", kind: ["2", "3", "4"] },
    { path: "socketio.path", kind: "text" },
    { path: "socketio.namespace", kind: "text" },
    { path: "socketio.transports", kind: "list" },
    { path: "socketio.parser", kind: ["json", "msgpack"] },
    { path: "socketio.listen", kind: "list" },
    { path: "socketio.auth", kind: "json" },
    ...session,
  ],
};

/** Options d'une connexion STOMP, en plus de celles du WebSocket. */
export const STOMP_OPTIONS: readonly FieldSpec[] = [
  { path: "stomp.host", kind: "text" },
  { path: "stomp.login", kind: "text" },
  { path: "stomp.passcode", kind: "text" },
  { path: "stomp.heartBeatMs", kind: "number" },
];

/** Clés que le format exige dès que leur groupe existe. */
const REQUIRED: Record<string, Record<string, unknown>> = {
  correlation: { request: "$.id", response: "$.id" },
  will: { topic: "" },
  signature: { privateKey: "", certificate: "" },
  encryption: { certificate: "" },
  saml: { issuer: "", audience: "" },
};

type Tree = Record<string, unknown>;
const isTree = (value: unknown): value is Tree =>
  typeof value === "object" && value !== null && !Array.isArray(value);

export function readPath(draft: Tree, path: string): unknown {
  return path.split(".").reduce<unknown>((at, key) => (isTree(at) ? at[key] : undefined), draft);
}

/** Copie de `draft` où `path` vaut `value` ; un groupe devenu vide disparaît. */
export function writePath<T extends Tree>(draft: T, path: string, value: unknown): T {
  const [head = "", ...rest] = path.split(".");
  const next: Tree = { ...draft };
  if (rest.length === 0) {
    if (value === undefined) delete next[head];
    else next[head] = value;
    return next as T;
  }
  const group = isTree(next[head]) ? next[head] : {};
  const changed = writePath(group, rest.join("."), value);
  const required = REQUIRED[head];
  const kept = Object.keys(changed).filter(
    (key) => !(required && key in required && changed[key] === required[key]),
  );
  // `stomp` vide a un sens : il ne s'éteint que par sa case.
  if (head === "stomp") next[head] = changed;
  else if (Object.keys(changed).length === 0 || (required && value === undefined && !kept.length)) {
    delete next[head];
  } else next[head] = { ...required, ...changed };
  return next as T;
}
