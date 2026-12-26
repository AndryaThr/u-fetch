/** Échanges avec `/api/admin` : session dans un cookie, jeton contre les demandes forgées. */
const BASE = "/api/admin";

export const KINDS = ["bug", "improvement", "remark", "other"] as const;
export const STATUSES = [
  "new",
  "todo",
  "in-progress",
  "done",
  "rejected",
  "not-planned",
  "undecided",
  "maybe",
  "duplicate",
] as const;
export type Kind = (typeof KINDS)[number];
export type Status = (typeof STATUSES)[number];

export interface Line {
  ticket: string;
  createdAt: number;
  kind: Kind;
  title: string;
  status: Status;
  version: string;
  system: string;
}
export interface List {
  total: number;
  pageSize: number;
  items: Line[];
  versions: string[];
  systems: string[];
}
export interface Detail extends Line {
  message: string;
  steps: string;
  expected: string;
  actual: string;
  email: string;
  source: string;
  language: string;
  duplicateOf: string | null;
  note: string;
  closedAt: number | null;
  history: { at: number; status: Status }[];
  duplicates: string[];
}
export interface Totals {
  views: number;
  visitors: number;
  downloads: number;
  openApp: number;
  feedback: number;
}
export interface Share {
  key: string;
  count: number;
}
export interface Dashboard {
  current: Totals;
  previous: Totals;
  days: Record<"views" | "visitors" | "downloads", number[]>;
  weeks: [day: number, count: number][];
  splits: Record<string, Share[]>;
}
export interface Downloads {
  total: number;
  pageSize: number;
  items: { at: number; version: string; file: string; system: string; kind: string }[];
}
export interface AuditEntry {
  at: number;
  action: string;
  detail: string;
}
export interface Update {
  tickets: string[];
  status?: Status;
  duplicateOf?: string;
  note?: string;
}

/** Refus du serveur ; `code` a son texte dans `admin.ftl`. */
export class ApiError extends Error {
  constructor(
    readonly code: string,
    /** Secondes à attendre. */
    readonly wait = 0,
  ) {
    super(code);
  }
}

export interface Api {
  login(email: string, password: string, code: string): Promise<void>;
  logout(everywhere: boolean): Promise<void>;
  list(filter: URLSearchParams): Promise<List>;
  detail(ticket: string): Promise<Detail>;
  update(change: Update): Promise<void>;
  remove(tickets: string[], password: string): Promise<void>;
  /** Contenu du fichier exporté. */
  export(filter: object, csv: boolean, password: string): Promise<Blob>;
  dashboard(from: number, to: number): Promise<Dashboard>;
  downloads(from: number, to: number, page: number): Promise<Downloads>;
  audit(): Promise<AuditEntry[]>;
}

/** `closed` : la session a pris fin, côté serveur ou ici. */
export function createApi(closed: () => void): Api & { resume(): Promise<boolean> } {
  let csrf = "";
  const call = async (path: string, body?: object): Promise<Response> => {
    const response = await fetch(BASE + path, {
      method: body ? "POST" : "GET",
      headers: body ? { "content-type": "application/json", "x-csrf": csrf } : {},
      body: body && JSON.stringify(body),
    }).catch(() => {
      throw new ApiError("offline");
    });
    if (response.ok) return response;
    const refusal = (await response.json().catch(() => ({}))) as {
      error?: string;
      retryAfter?: number | null;
    };
    if (refusal.error === "session") closed();
    throw new ApiError(refusal.error ?? "offline", refusal.retryAfter ?? 0);
  };
  const get = async <T>(path: string) => (await (await call(path)).json()) as T;
  const open = async (response: Response) => {
    csrf = ((await response.json()) as { csrf: string }).csrf;
  };
  return {
    async resume() {
      try {
        await open(await call("/session"));
        return true;
      } catch {
        return false;
      }
    },
    login: async (email, password, code) => open(await call("/login", { email, password, code })),
    async logout(everywhere) {
      await call(everywhere ? "/logout-all" : "/logout", {});
      closed();
    },
    list: (filter) => get(`/feedback?${filter}`),
    detail: (ticket) => get(`/feedback/${encodeURIComponent(ticket)}`),
    update: async (change) => void (await call("/feedback/update", change)),
    remove: async (tickets, password) =>
      void (await call("/feedback/delete", { tickets, password })),
    export: async (filter, csv, password) =>
      (await call("/feedback/export", { filter, csv, password })).blob(),
    dashboard: (from, to) => get(`/dashboard?from=${from}&to=${to}`),
    downloads: (from, to, page) => get(`/downloads?from=${from}&to=${to}&page=${page}`),
    audit: () => get("/audit"),
  };
}
