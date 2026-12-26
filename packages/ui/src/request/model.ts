/** Brouillons de requête échangés avec le cœur (même forme que le YAML, en JSON). */

export type BodyType =
  "none" | "json" | "xml" | "text" | "html" | "javascript" | "form" | "urlencoded" | "binary";

export const BODY_TYPES: readonly BodyType[] = [
  "none",
  "json",
  "xml",
  "text",
  "html",
  "javascript",
  "form",
  "urlencoded",
  "binary",
];

export interface KeyValueDraft {
  name: string;
  value?: string;
  enabled?: boolean;
  description?: string;
  [key: string]: unknown;
}

export interface FormFieldDraft extends KeyValueDraft {
  type?: "text" | "file";
  src?: string;
  contentType?: string;
}

export interface BodyDraft {
  type: BodyType;
  content?: string;
  src?: string;
  fields?: FormFieldDraft[];
  [key: string]: unknown;
}

/** Champs de `RequestDefaults` utiles à l'onglet Réglages de la requête. */
export interface RequestSettingsDraft {
  timeoutMs?: number | null;
  connectTimeoutMs?: number | null;
  followRedirects?: boolean | null;
  maxRedirects?: number | null;
  keepMethodOnRedirect?: boolean | null;
  authOnRedirect?: boolean | null;
  verifyTls?: boolean | null;
  tlsMinVersion?: string | null;
  tlsCiphers?: string | null;
  httpVersion?: string | null;
  useAltSvc?: boolean | null;
  cookieJar?: boolean | null;
  removeReferer?: boolean | null;
  encodeUrl?: boolean | null;
  userAgent?: string | null;
  decompress?: boolean | null;
  proxy?: string | null;
  [key: string]: unknown;
}

/** Scripts pre-request / post-response d'une requête (plan 26). */
export interface ScriptsDraft {
  preRequest?: string;
  postResponse?: string;
  dialect?: string;
  [key: string]: unknown;
}

/** Attentes vérifiées sans script (plans 27 et 54). */
export interface ExpectDraft {
  /** Schéma JSON de la réponse. */
  schema?: unknown;
  [key: string]: unknown;
}

export interface RequestDraft {
  format: number;
  id: string;
  name: string;
  order?: string;
  method: string;
  url: string;
  pathParams?: KeyValueDraft[];
  params?: KeyValueDraft[];
  headers?: KeyValueDraft[];
  body?: BodyDraft;
  auth?: { type: string; [key: string]: unknown };
  scripts?: ScriptsDraft;
  expect?: ExpectDraft;
  settings?: RequestSettingsDraft;
  docs?: string;
  [key: string]: unknown;
}

export interface SoapDraft {
  format: number;
  id: string;
  name: string;
  order?: string;
  url: string;
  soapVersion: "1.1" | "1.2";
  action?: string;
  /** Fichier WSDL de la collection. */
  wsdl?: string;
  soap?: {
    service?: string;
    port?: string;
    operation?: string;
    attachments?: { id: string; src: string; contentType?: string }[];
    [key: string]: unknown;
  };
  headers?: KeyValueDraft[];
  envelope: string;
  auth?: { type: string; [key: string]: unknown };
  scripts?: ScriptsDraft;
  expect?: ExpectDraft;
  settings?: RequestSettingsDraft;
  docs?: string;
  [key: string]: unknown;
}

export const GRAPHQL_TRANSPORTS = ["post", "get", "multipart", "ws", "sse"] as const;
export type GraphqlTransport = (typeof GRAPHQL_TRANSPORTS)[number];

/** Fichier donné à une variable `Upload`. */
export interface GraphqlFileDraft {
  variable: string;
  src: string;
  contentType?: string;
}

/** Requête `.gql.yaml` (plan 20) : requête HTTP enrichie, sans body classique. */
export interface GraphqlDraft {
  format: number;
  id: string;
  name: string;
  order?: string;
  url: string;
  schema?: string;
  transport?: GraphqlTransport;
  operationName?: string;
  graphql: {
    query: string;
    variables?: string;
    files?: GraphqlFileDraft[];
    [key: string]: unknown;
  };
  headers?: KeyValueDraft[];
  auth?: { type: string; [key: string]: unknown };
  scripts?: ScriptsDraft;
  expect?: ExpectDraft;
  settings?: RequestSettingsDraft;
  docs?: string;
  [key: string]: unknown;
}

export const LLM_PROVIDERS = ["openai", "anthropic", "ollama", "compatible"] as const;

export interface LlmMessageDraft {
  role: "system" | "user" | "assistant" | "tool";
  content: string;
  /** Outils demandés par ce message `assistant`. */
  toolCalls?: { id: string; name: string; arguments: string }[];
  /** Appel auquel répond ce message `tool`. */
  toolCallId?: string;
  [key: string]: unknown;
}

/** Requête `.llm.yaml` (plan 50) : le cœur en fait le body de chaque fournisseur. */
export interface LlmDraft {
  format: number;
  id: string;
  name: string;
  order?: string;
  provider: (typeof LLM_PROVIDERS)[number];
  /** Absente : adresse du fournisseur. */
  url?: string;
  model: string;
  system?: string;
  messages?: LlmMessageDraft[];
  headers?: KeyValueDraft[];
  auth?: { type: string; [key: string]: unknown };
  settings?: RequestSettingsDraft;
  docs?: string;
  [key: string]: unknown;
}

export type AnyRequestDraft = RequestDraft | SoapDraft | GraphqlDraft | LlmDraft;

export function isLlm(draft: AnyRequestDraft): draft is LlmDraft {
  return typeof (draft as LlmDraft).provider === "string";
}

export function isGraphql(draft: AnyRequestDraft): draft is GraphqlDraft {
  const graphql = (draft as GraphqlDraft).graphql;
  return typeof graphql === "object" && graphql !== null;
}

/** Subscriptions : la requête s'ouvre comme une session (plan 45). */
export const isSubscription = (draft: AnyRequestDraft): boolean =>
  isGraphql(draft) && (draft.transport === "ws" || draft.transport === "sse");

export function isSoap(draft: AnyRequestDraft): draft is SoapDraft {
  return (
    typeof (draft as SoapDraft).soapVersion === "string" ||
    typeof (draft as SoapDraft).envelope === "string"
  );
}

/** Requête HTTP ordinaire : tout ce qui n'est pas un protocole à part. */
export function isRequest(draft: AnyRequestDraft): draft is RequestDraft {
  return !isSoap(draft) && !isGraphql(draft) && !isLlm(draft);
}

/** Langage CodeMirror d'un body textuel ; `undefined` pour les types sans texte. */
export function bodyLanguage(type: BodyType): "json" | "xml" | "html" | "javascript" | undefined {
  switch (type) {
    case "json":
      return "json";
    case "xml":
      return "xml";
    case "html":
      return "html";
    case "javascript":
      return "javascript";
    default:
      return undefined;
  }
}

/** Méthodes proposées dans la liste ; la saisie reste libre (PURGE, PROPFIND…). */
export const COMMON_METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"] as const;

/** En-têtes courants proposés par l'autocomplétion. */
export const COMMON_HEADERS = [
  "Accept",
  "Authorization",
  "Cache-Control",
  "Content-Type",
  "Cookie",
  "If-None-Match",
  "Origin",
  "Pragma",
  "Referer",
  "User-Agent",
  "X-API-Key",
  "X-Requested-With",
  "X-Request-Id",
] as const;

/** Description d'un fichier ; vide, la clé disparaît. */
export function withDocs<T extends { docs?: string }>(item: T, docs: string): T {
  const { docs: _, ...rest } = item;
  return (docs.trim() ? { ...rest, docs } : rest) as T;
}
