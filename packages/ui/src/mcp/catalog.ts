import type { Event as RealtimeEvent } from "../bindings";
import type { JsonSchema } from "../editor/jsonSchema";
import type { McpCallDraft } from "../realtime/model";

/** Élément proposé par un serveur MCP, ramené à ce qu'il faut pour l'appeler. */
export interface McpItem {
  kind: McpCallDraft["kind"];
  /** Nom de l'outil ou du prompt, URI (ou modèle d'URI) de la ressource. */
  target: string;
  label: string;
  description?: string;
  /** Arguments attendus ; absent : aucun. */
  schema?: JsonSchema & { required?: string[] };
}

type Raw = Record<string, unknown>;

interface List {
  /** Capacité annoncée par le serveur. */
  capability: string;
  key: string;
  read(raw: Raw): McpItem;
}

const text = (value: unknown) => (typeof value === "string" && value ? value : undefined);

const resource = (address: string) => (raw: Raw) => ({
  kind: "resource" as const,
  target: String(raw[address] ?? ""),
  label: text(raw.title) ?? String(raw.name ?? raw[address] ?? ""),
  description: text(raw.description),
});

/** Listes du protocole, dans l'ordre d'affichage. */
export const LISTS: Record<string, List> = {
  "tools/list": {
    capability: "tools",
    key: "tools",
    read: (raw) => ({
      kind: "tool",
      target: String(raw.name ?? ""),
      label: text(raw.title) ?? String(raw.name ?? ""),
      description: text(raw.description),
      schema: raw.inputSchema as McpItem["schema"],
    }),
  },
  "resources/list": { capability: "resources", key: "resources", read: resource("uri") },
  "resources/templates/list": {
    capability: "resources",
    key: "resourceTemplates",
    read: resource("uriTemplate"),
  },
  "prompts/list": {
    capability: "prompts",
    key: "prompts",
    read: (raw) => {
      const args = (raw.arguments as { name: string; description?: string }[] | undefined) ?? [];
      return {
        kind: "prompt",
        target: String(raw.name ?? ""),
        label: text(raw.title) ?? String(raw.name ?? ""),
        description: text(raw.description),
        schema: args.length
          ? {
              type: "object",
              properties: Object.fromEntries(
                args.map(({ name, description }) => [name, { type: "string", description }]),
              ),
              required: (args as { name: string; required?: boolean }[])
                .filter(({ required }) => required)
                .map(({ name }) => name),
            }
          : undefined,
      };
    },
  },
};

/** Demande d'une liste, à partir de la page `cursor`. */
export const listMessage = (method: string, cursor?: string) => ({
  kind: "message" as const,
  value: {
    type: "json",
    content: JSON.stringify({ method, params: cursor === undefined ? {} : { cursor } }),
  },
});

/** Méthodes de liste que le serveur sait servir, d'après sa présentation. */
export function listsOf(presentation: string | undefined): string[] {
  try {
    const { capabilities = {} } = JSON.parse(presentation ?? "") as { capabilities?: Raw };
    return Object.keys(LISTS).filter((method) => LISTS[method]!.capability in capabilities);
  } catch {
    return [];
  }
}

export interface Catalog {
  items: McpItem[];
  /** Pages suivantes à demander, par méthode. */
  next: ReadonlyMap<string, string>;
  /** Une liste a été demandée depuis l'ouverture. */
  asked: boolean;
}

/** Listes lues dans le journal ; une nouvelle demande sans curseur recommence la sienne. */
export function catalogOf(events: readonly RealtimeEvent[]): Catalog {
  const lists = new Map<string, McpItem[]>();
  const next = new Map<string, string>();
  const cursors = new Map<number, string | undefined>();
  for (const event of events) {
    const method = event.name ?? "";
    const list = LISTS[method];
    if (!list || event.kind !== "text") continue;
    try {
      const { params, result } = JSON.parse(event.text) as { params?: Raw; result?: Raw };
      if (event.direction === "sent") {
        cursors.set(event.seq, text(params?.cursor));
        next.delete(method);
      } else if (Array.isArray(result?.[list.key])) {
        const more = (result[list.key] as Raw[]).map(list.read);
        const known = cursors.get(event.replyTo ?? -1) ? (lists.get(method) ?? []) : [];
        lists.set(method, [...known, ...more]);
        const cursor = text(result.nextCursor);
        if (cursor) next.set(method, cursor);
      }
    } catch {
      // Message coupé ou étranger au protocole : le journal le montre.
    }
  }
  return {
    items: Object.keys(LISTS).flatMap((method) => lists.get(method) ?? []),
    next,
    asked: cursors.size > 0,
  };
}
