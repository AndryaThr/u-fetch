import axe from "axe-core";
import schema from "../../../schemas/settings.schema.json?raw";
import type {
  CollectionInfo,
  Converted,
  Diagnostic,
  Effective,
  ImportSummary,
  EffectiveAuth,
  EntryKind,
  EnvironmentsState,
  ExecEvent,
  GitOverview,
  GlobalVariable,
  BodyFormat,
  ImplicitHeader,
  IndexEntry,
  JsonValue,
  ItemRef,
  Layer,
  Match,
  SearchHit,
  Theme,
  ThemeInfo,
  TeamState,
  TemplatePreview,
  TreeSnapshot,
} from "./bindings";
import { DEFAULT_FONTS } from "./theme/fonts";
import { resolveScheme, SCHEMES } from "./theme/apply";
import type { Transport } from "./transport";

type Json = Record<string, unknown>;

/** Défauts réduits pour les tests (le vrai `builtin` vit dans uf-model). */
const DEFAULTS: Json = {
  general: { language: "system", theme: "system", density: "comfortable" },
  fonts: structuredClone(DEFAULT_FONTS),
  requestDefaults: {
    timeoutMs: 30000,
    followRedirects: true,
    httpVersion: "auto",
    useAltSvc: false,
    proxy: "system",
  },
  shortcuts: [],
};

function leaves(value: unknown, prefix: string, out: string[]) {
  if (value && typeof value === "object" && !Array.isArray(value)) {
    for (const [k, v] of Object.entries(value)) leaves(v, prefix ? `${prefix}.${k}` : k, out);
  } else out.push(prefix);
  return out;
}

function merge(base: Json, top: Json): Json {
  const out: Json = structuredClone(base);
  for (const [k, v] of Object.entries(top)) {
    const b = out[k];
    out[k] =
      v && typeof v === "object" && !Array.isArray(v) && b && typeof b === "object"
        ? merge(b as Json, v as Json)
        : v;
  }
  return out;
}

function setPath(target: Json, path: string, value: unknown) {
  const keys = path.split(".");
  let node = target;
  for (const key of keys.slice(0, -1)) node = (node[key] ??= {}) as Json;
  node[keys.at(-1)!] = value;
}

function removePath(target: Json, path: string) {
  const keys = path.split(".");
  let node: Json | undefined = target;
  for (const key of keys.slice(0, -1)) node = node?.[key] as Json | undefined;
  if (node) delete node[keys.at(-1)!];
}

/** Paramètres en mémoire : couche utilisateur au-dessus de défauts réduits. */
export function fakeSettings() {
  let user: Json = {};
  const listeners: ((e: Effective) => void)[] = [];
  const effective = (): Effective => {
    const origin: Record<string, Layer> = {};
    for (const path of leaves(DEFAULTS, "", [])) origin[path] = "builtin";
    for (const path of leaves(user, "", [])) origin[path] = "user";
    return { value: merge(DEFAULTS, user), origin, warnings: [] };
  };
  return {
    user: () => user,
    /** Simule une modification externe du fichier. */
    replace(next: Json) {
      user = next;
      for (const l of listeners) l(effective());
    },
    transport: {
      settingsGet: async () => effective(),
      settingsSchema: async () => schema,
      settingsSet: async (_scope: Layer, path: string, value: unknown) => {
        if (path === "requestDefaults.timeoutMs" && typeof value !== "number") {
          throw { code: "settings-invalid", args: { path, layer: "user", value: String(value) } };
        }
        const bad =
          path === "proxy.exclude" ? (value as string[]).findIndex((v) => /\//.test(v)) : -1;
        if (bad >= 0) {
          const args = { value: (value as string[])[bad]!, index: bad, field: "value" };
          throw { code: "settings-host-invalid", args };
        }
        setPath(user, path, value);
        return effective();
      },
      settingsReset: async (_scope: Layer, path: string | null) => {
        if (path) removePath(user, path);
        else user = {};
        return effective();
      },
      settingsImport: async () => effective(),
      settingsExport: async () => "",
      onSettingsChanged: async (listener: (e: Effective) => void) => {
        listeners.push(listener);
      },
    } satisfies Partial<Transport>,
  };
}

/** Collection de test. */
export function themeOf(id: string): Theme {
  const scheme = resolveScheme(id);
  const colors: Record<string, string> = {};
  const syntax: Record<string, string> = {};
  const shapes: Record<string, string> = {};
  const labels: Record<string, string> = {};
  for (const [key, value] of Object.entries(scheme)) {
    if (key.startsWith("syntax.")) syntax[key.slice("syntax.".length)] = value;
    else if (key.startsWith("@shape.")) shapes[key.slice("@shape.".length)] = value;
    else if (key.startsWith("@label.")) labels[key.slice("@label.".length)] = value;
    else colors[key] = value;
  }
  return { name: id, extends: null, colors, syntax, shapes, labels };
}

/** Collection de test. */
export function collectionInfo(id: string, name: string, extra: Partial<CollectionInfo> = {}) {
  return {
    id,
    name,
    path: `/collections/${id}`,
    color: null,
    archived: false,
    tags: [],
    addedAt: 0,
    lastOpenedAt: null,
    missing: false,
    branch: "main",
    favorite: false,
    trusted: true,
    ...extra,
  } satisfies CollectionInfo;
}

const sameItem = (a: ItemRef, b: ItemRef) =>
  a.kind === b.kind && a.collectionId === b.collectionId && (a.itemId ?? "") === (b.itemId ?? "");

/** Gestionnaire de collections en mémoire. `calls` garde la trace des appels. */
export function fakeCollections(initial: CollectionInfo[] = []) {
  let list = structuredClone(initial);
  let favorites: ItemRef[] = initial
    .filter((c) => c.favorite)
    .map((c) => ({ kind: "collection", collectionId: c.id, itemId: "" }));
  const recents: ItemRef[] = [];
  const ui = new Map<string, string>();
  const calls: unknown[][] = [];
  let next = initial.length;
  const unknown = (id: string) => ({ code: "collection-unknown", args: { id } });
  const find = (id: string) => {
    const c = list.find((c) => c.id === id);
    if (!c) throw unknown(id);
    return c;
  };
  const view = (c: CollectionInfo): CollectionInfo => ({
    ...c,
    favorite: favorites.some((f) => sameItem(f, { kind: "collection", collectionId: c.id })),
  });
  const add = (name: string, path: string) => {
    const c = collectionInfo(`C${++next}`, name, { path });
    list.push(c);
    return { collection: view(c), warnings: [] };
  };
  return {
    calls,
    ui,
    transport: {
      collectionsList: async () => list.map(view),
      collectionCreate: async (parent: string | null, name: string) => {
        calls.push(["create", parent, name]);
        return add(name, `${parent ?? "/default"}/${name.toLowerCase()}`);
      },
      collectionClone: async (url: string, parent: string | null, onProgress) => {
        calls.push(["clone", url, parent]);
        onProgress({ name: "repo", phase: "Receiving objects", percent: 50 });
        return add("repo", `${parent ?? "/default"}/repo`);
      },
      collectionCloneCancel: async () => {
        calls.push(["cancel"]);
      },
      collectionAdd: async (path: string) => {
        calls.push(["add", path]);
        return add(path.split("/").pop() ?? path, path);
      },
      collectionUnpushed: async (id: string) => find(id).tags.includes("unpushed"),
      collectionRemove: async (id: string, deleteFiles: boolean) => {
        find(id);
        calls.push(["remove", id, deleteFiles]);
        list = list.filter((c) => c.id !== id);
        favorites = favorites.filter((f) => f.collectionId !== id);
        return null;
      },
      collectionRelocate: async (id: string, path: string) => {
        const c = find(id);
        Object.assign(c, { path, missing: false });
        return view(c);
      },
      collectionSet: async (
        id: string,
        color: string | null,
        tags: string[],
        archived: boolean,
      ) => {
        const c = find(id);
        Object.assign(c, { color, tags, archived });
        return view(c);
      },
      collectionTrust: async (id: string, trusted: boolean) => {
        calls.push(["trust", id, trusted]);
        const c = find(id);
        Object.assign(c, { trusted });
        return view(c);
      },
      favoriteToggle: async (item: ItemRef) => {
        find(item.collectionId);
        const had = favorites.some((f) => sameItem(f, item));
        favorites = had ? favorites.filter((f) => !sameItem(f, item)) : [...favorites, item];
        return !had;
      },
      favoritesList: async () => structuredClone(favorites),
      favoritesReorder: async (order: ItemRef[]) => {
        const rank = (f: ItemRef) => {
          const i = order.findIndex((o) => sameItem(o, f));
          return i < 0 ? Infinity : i;
        };
        favorites = [...favorites].sort((a, b) => rank(a) - rank(b));
        return structuredClone(favorites);
      },
      recentsList: async () => structuredClone(recents),
      collectionOpened: async (item: ItemRef) => {
        find(item.collectionId);
        const i = recents.findIndex((r) => sameItem(r, item));
        if (i >= 0) recents.splice(i, 1);
        recents.unshift(item);
        return null;
      },
      collectionsExport: async () => "- path: /a\n",
      collectionsImport: async (yaml: string) => {
        calls.push(["import", yaml]);
        return { added: [], errors: [] };
      },
      uiStateGet: async (key: string) => ui.get(key) ?? null,
      uiStateSet: async (key: string, value: string) => {
        ui.set(key, value);
        return null;
      },
      native: true,
      pickFolder: async () => "/picked/folder",
      pickFile: async () => "/picked/file",
      pathCheck: async (path: string) => ({
        resolved: path.replace(/^~/, "/home/me"),
        exists: true,
        folder: false,
        readOnly: false,
        relative: path.startsWith(".") ? path : null,
        secret: false,
        suggestions: [],
      }),
      folderCreate: async () => null,
      folderOpen: async () => null,
      fileAdopt: async (_collectionId: string, path: string) => `./files/${path.split("/").pop()}`,
      fileAdoptContent: async (_collectionId: string, name: string) => `./files/${name}`,
      saveText: async (name: string, text: string) => {
        calls.push(["save", name, text]);
        return true;
      },
    } satisfies Partial<Transport>,
  };
}

/** Nœud de test ; `parent` : chemin du dossier parent. */
export function entry(
  kind: EntryKind,
  name: string,
  parent: string | null = null,
  extra: Partial<IndexEntry> = {},
): IndexEntry {
  const dir = parent ? parent.replace(/\/_folder\.yaml$/, "") : "collection";
  const slug = name.toLowerCase().replace(/[^a-z0-9]+/g, "-");
  // Seuls les protocoles temps réel portent le nom de leur sorte dans le suffixe.
  const suffix = ["ws", "sse", "sio", "grpc", "mqtt", "llm", "mcp"].includes(kind) ? kind : "req";
  const path = kind === "folder" ? `${dir}/${slug}/_folder.yaml` : `${dir}/${slug}.${suffix}.yaml`;
  return {
    id: `id-${slug}`,
    path,
    kind,
    name,
    order: null,
    parent,
    docs: null,
    method: kind === "request" ? "GET" : null,
    url: kind === "request" ? `/${slug}` : null,
    ...extra,
  };
}

/**
 * Arbres de collections en mémoire : l'ordre est celui des listes (pas de clé
 * `order`). Chaque opération renvoie l'arbre aux abonnés. `hits` : résultats de recherche.
 */
export function fakeTrees(initial: Record<string, IndexEntry[]> = {}, hits: SearchHit[] = []) {
  const trees = new Map(Object.entries(structuredClone(initial)));
  const listeners = new Map<string, ((s: TreeSnapshot) => void)[]>();
  const calls: unknown[][] = [];
  const list = (id: string) => trees.get(id) ?? [];
  const ordered = (entries: IndexEntry[]) => {
    const out: IndexEntry[] = [];
    const visit = (parent: string | null) => {
      for (const e of entries.filter((e) => (e.parent ?? null) === parent)) {
        out.push(e);
        visit(e.path);
      }
    };
    visit(null);
    return out;
  };
  const emit = (id: string) => {
    const snapshot = { entries: ordered(list(id)), issues: [], notes: [] };
    for (const l of listeners.get(id) ?? []) l(structuredClone(snapshot));
  };
  const descendants = (entries: IndexEntry[], path: string): Set<string> => {
    const out = new Set([path]);
    for (const e of entries) if (e.parent && out.has(e.parent)) out.add(e.path);
    return out;
  };
  return {
    calls,
    trees,
    transport: {
      collectionOpen: async (id: string, onTree: (s: TreeSnapshot) => void) => {
        listeners.set(id, [...(listeners.get(id) ?? []), onTree]);
        onTree({ entries: ordered(list(id)), issues: [], notes: [] });
        return null;
      },
      itemCreate: async (id: string, kind: EntryKind, parent: string | null, name: string) => {
        calls.push(["create", id, kind, parent, name]);
        const e = entry(kind, name, parent);
        trees.set(id, [...list(id), e]);
        emit(id);
        return e.path;
      },
      itemRename: async (id: string, path: string, name: string) => {
        calls.push(["rename", id, path, name]);
        trees.set(
          id,
          list(id).map((e) => (e.path === path ? { ...e, name } : e)),
        );
        emit(id);
        return path;
      },
      itemDuplicate: async (id: string, path: string, name: string) => {
        calls.push(["duplicate", id, path, name]);
        const entries = list(id);
        const at = entries.findIndex((e) => e.path === path);
        const copy = { ...entries[at]!, name, path: path.replace(/(\.req\.yaml)$/, "-copy$1") };
        trees.set(id, [...entries.slice(0, at + 1), copy, ...entries.slice(at + 1)]);
        emit(id);
        return copy.path;
      },
      itemDelete: async (id: string, path: string) => {
        calls.push(["delete", id, path]);
        const gone = descendants(list(id), path);
        trees.set(
          id,
          list(id).filter((e) => !gone.has(e.path)),
        );
        emit(id);
        return null;
      },
      itemMove: async (id: string, path: string, parent: string | null, position: number) => {
        calls.push(["move", id, path, parent, position]);
        const entries = list(id);
        const moved = { ...entries.find((e) => e.path === path)!, parent };
        const rest = entries.filter((e) => e.path !== path);
        const siblings = rest.filter((e) => (e.parent ?? null) === parent);
        const anchor = siblings[position];
        const at = anchor ? rest.indexOf(anchor) : rest.length;
        trees.set(id, [...rest.slice(0, at), moved, ...rest.slice(at)]);
        emit(id);
        return path;
      },
      search: async (query: string, collectionId: string | null, onHit: (h: SearchHit) => void) => {
        calls.push(["search", query, collectionId]);
        const found = hits.filter(
          (h) =>
            h.preview.toLowerCase().includes(query.toLowerCase()) &&
            (collectionId === null || h.collectionId === collectionId),
        );
        for (const h of found) onHit(h);
        return found.length;
      },
      searchCancel: async () => {
        calls.push(["cancel"]);
      },
      searchReplacePlan: async () => ({ id: 1, edits: [], skipped: [] }),
      searchReplaceApply: async () => ({ files: 0, count: 0 }),
      searchReplaceUndo: async () => ({ files: 0, count: 0 }),
    } satisfies Partial<Transport>,
  };
}

/** Requêtes HTTP en mémoire (plan 13) : lecture, enregistrement, en-têtes implicites et envoi simulé. */
export function fakeRequests(initial: Record<string, JsonValue> = {}) {
  const files = new Map<string, JsonValue>(Object.entries(structuredClone(initial)));
  const calls: unknown[][] = [];
  let nextId = 0;
  return {
    files,
    calls,
    transport: {
      requestRead: async (collectionId: string, path: string) => {
        calls.push(["read", collectionId, path]);
        const value = files.get(path);
        if (value === undefined) throw { code: "item-unknown", args: { path } };
        return structuredClone(value);
      },
      requestSave: async (collectionId: string, path: string, request: JsonValue) => {
        calls.push(["save", collectionId, path, request]);
        files.set(path, structuredClone(request));
        return null;
      },
      requestImplicitHeaders: async (collectionId: string, _path: string, _request: JsonValue) => {
        calls.push(["implicit", collectionId]);
        return [
          { name: "Host", value: "example.test" },
          { name: "Content-Type", value: null },
        ] satisfies ImplicitHeader[];
      },
      requestDesktopOnly: async () => ({ scripts: false, auth: null }),
      requestVerifiesTls: async (_collectionId: string, _path: string, request: JsonValue) => {
        const { settings } = request as { settings?: { verifyTls?: boolean } };
        return settings?.verifyTls !== false;
      },
      requestSend: async (
        collectionId: string,
        _path: string,
        request: JsonValue,
        _save: boolean,
        onEvent: (event: ExecEvent) => void,
      ) => {
        calls.push(["send", collectionId]);
        const id = ++nextId;
        const meta = {
          status: 200,
          reason: "OK",
          version: "HTTP/1.1",
          headers: [],
          size: 0,
          timings: {
            namelookup: 0,
            connect: 0,
            appconnect: 0,
            pretransfer: 0,
            starttransfer: 0,
            total: 1,
          },
          remoteIp: "127.0.0.1",
          url: "",
          redirects: 0,
          onDisk: false,
          compressedSize: null,
          setCookies: [],
          llm: null,
          fileName: "response.bin",
          saved: null,
          partial: null,
          restarted: false,
          tlsUnverified:
            (request as { settings?: { verifyTls?: boolean } }).settings?.verifyTls === false,
        };
        queueMicrotask(() => {
          onEvent({ event: "headers", status: 200, version: "HTTP/1.1", headers: [] });
          onEvent({ event: "done", meta });
        });
        return id;
      },
      realtimeOpen: async () => 1,
      realtimeSend: async () => 1,
      realtimeClose: async () => {},
      realtimeArchive: async () => [],
      realtimeEvents: async () => [],
      realtimeCompare: async () => [],
      realtimeExport: async () => true,
      requestAccept: async (execId: number) => {
        calls.push(["accept", execId]);
      },
      requestReceive: async (execId: number, name: string) => {
        calls.push(["receive", execId, name]);
        return `/downloads/${name}`;
      },
      requestContinue: async (execId: number) => {
        calls.push(["continue", execId]);
        return ++nextId;
      },
      requestCancel: async (execId: number) => {
        calls.push(["cancel", execId]);
      },
      scriptLint: async (code: string) => {
        calls.push(["lint", code]);
        return [];
      },
      scriptConvert: async (code: string) => ({ code: `pm(${code})`, notes: [] }),
      assertionGenerate: async (path: string, kind: string, value: JsonValue) => {
        calls.push(["assertion", path, kind, value]);
        return `pm.test(${JSON.stringify(`${path} ${kind}`)}, () => {});`;
      },
      snapshotSave: async (
        collectionId: string,
        path: string,
        name: string,
        execId: number,
        _meta: JsonValue,
        ignore: string[],
      ) => {
        calls.push(["snapshot", collectionId, path, name, execId, ignore]);
        return `${path}.snapshots/${name}.yaml`;
      },
      responseJsonpath: async (_execId: number, expression: string) => {
        calls.push(["jsonpath", expression]);
        return { values: [], more: false };
      },
      responseSchema: async () => ({ type: "object" }),
      responseTable: async (_execId: number, path: string | null) => {
        calls.push(["table", path]);
        return { columns: [], rows: [], total: 0, offset: 0 };
      },
    } satisfies Partial<Transport>,
  };
}

/** Variables, environnements et diagnostics en mémoire (plan 14). */
export function fakeVariables(
  initial: Partial<EnvironmentsState> = {},
  initialTeam: Partial<TeamState> = {},
) {
  let state: EnvironmentsState = {
    environments: [],
    active: null,
    defaultEnvironment: null,
    globals: [],
    collection: [],
    ...structuredClone(initial),
  };
  const calls: unknown[][] = [];
  const secrets = new Map<string, string>();
  const teamSecrets = new Map<string, string>();
  const teamKey = (environmentPath: string, name: string) => `${environmentPath}::${name}`;
  const team: TeamState = {
    publicKey: "age1test",
    recipients: [],
    files: [],
    ...structuredClone(initialTeam),
  };
  const snapshot = () => structuredClone(state);
  return {
    calls,
    secrets,
    teamSecrets,
    state: () => state,
    team: () => structuredClone(team),
    transport: {
      environmentsList: async (collectionId: string) => {
        calls.push(["envs", collectionId]);
        return snapshot();
      },
      environmentActivate: async (collectionId: string, id: string | null) => {
        calls.push(["activate", collectionId, id]);
        state.active = id;
        for (const env of state.environments) env.active = env.id === id;
        return snapshot();
      },
      environmentSave: async (
        collectionId: string,
        environment: JsonValue,
        path: string | null,
      ) => {
        calls.push(["envSave", collectionId, environment, path]);
        const draft = environment as {
          id?: string;
          name?: string;
          color?: string | null;
          protected?: boolean;
          variables?: EnvironmentsState["collection"];
        };
        const existing = draft.id ? state.environments.find((e) => e.id === draft.id) : undefined;
        if (existing) {
          existing.name = draft.name ?? existing.name;
          existing.color = draft.color ?? existing.color;
          existing.protected = draft.protected ?? existing.protected;
          existing.draft = structuredClone(environment);
          return snapshot();
        }
        const id = draft.id || "ENV-new";
        state.environments.push({
          id,
          name: draft.name ?? "env",
          color: draft.color ?? null,
          protected: draft.protected ?? false,
          active: false,
          path: path ?? `environments/${id}.yaml`,
          draft: structuredClone(environment),
          variables: draft.variables ? structuredClone(draft.variables) : [],
        });
        return snapshot();
      },
      environmentDelete: async (collectionId: string, path: string) => {
        calls.push(["envDelete", collectionId, path]);
        state.environments = state.environments.filter((e) => e.path !== path);
        return snapshot();
      },
      variableSetCurrent: async (
        collectionId: string,
        scope: string,
        environmentId: string | null,
        name: string,
        value: string | null,
      ) => {
        calls.push(["current", collectionId, scope, environmentId, name, value]);
        const list =
          scope === "environment"
            ? state.environments.find((e) => e.id === environmentId)?.variables
            : state.collection;
        const variable = list?.find((v) => v.name === name);
        if (variable) {
          variable.current = value;
          variable.overridden = value !== null;
          variable.defined = value !== null || variable.defined;
        }
        return snapshot();
      },
      globalSet: async (name: string, value: string, secret: boolean) => {
        calls.push(["globalSet", name, value, secret]);
        const existing = state.globals.find((g) => g.name === name);
        if (existing) Object.assign(existing, { value, secret });
        else state.globals.push({ name, value, secret });
        return structuredClone(state.globals) satisfies GlobalVariable[];
      },
      globalDelete: async (name: string) => {
        calls.push(["globalDelete", name]);
        state.globals = state.globals.filter((g) => g.name !== name);
        return structuredClone(state.globals);
      },
      collectionLint: async (collectionId: string) => {
        calls.push(["lint", collectionId]);
        return [] satisfies Diagnostic[];
      },
      secretSet: async (collectionId: string, envId: string, name: string, value: string) => {
        calls.push(["secretSet", collectionId, envId, name]);
        secrets.set(`${collectionId}/${envId}/${name}`, value);
        return null;
      },
      secretDelete: async (collectionId: string, envId: string, name: string) => {
        calls.push(["secretDelete", collectionId, envId, name]);
        secrets.delete(`${collectionId}/${envId}/${name}`);
        return null;
      },
      secretStatus: async (collectionId: string, envId: string, name: string) =>
        secrets.has(`${collectionId}/${envId}/${name}`),
      teamState: async () => structuredClone(team),
      teamRecipientAdd: async (_collectionId: string, name: string, publicKey: string) => {
        calls.push(["teamRecipientAdd", _collectionId, name, publicKey]);
        team.recipients = [...team.recipients, { name, publicKey }];
        return structuredClone(team);
      },
      teamRecipientRemove: async (_collectionId: string, nameOrKey: string) => {
        calls.push(["teamRecipientRemove", _collectionId, nameOrKey]);
        team.recipients = team.recipients.filter(
          (recipient) => recipient.name !== nameOrKey && recipient.publicKey !== nameOrKey,
        );
        return structuredClone(team);
      },
      teamSecretSet: async (
        _collectionId: string,
        environmentPath: string,
        name: string,
        value: string | null,
      ) => {
        calls.push(["teamSecretSet", _collectionId, environmentPath, name, value]);
        const key = teamKey(environmentPath, name);
        if (value === null) teamSecrets.delete(key);
        else teamSecrets.set(key, value);
        const file = environmentPath.replace(/\.yaml$/, ".secrets.age");
        const remaining = [...teamSecrets.keys()].some((entry) =>
          entry.startsWith(`${environmentPath}::`),
        );
        if (value !== null && !team.files.includes(file)) team.files = [...team.files, file];
        if (value === null && !remaining) team.files = team.files.filter((entry) => entry !== file);
        return structuredClone(team);
      },
      resolvePreview: async (collectionId: string, path: string, template: string) => {
        calls.push(["preview", collectionId, path, template]);
        return { text: template, refs: [] } satisfies TemplatePreview;
      },
      requestAuth: async (_collectionId: string, path: string, request: JsonValue) => {
        const type = (request as { auth?: { type?: string } } | null)?.auth?.type ?? "inherit";
        return {
          config: { type },
          kind: type,
          source: type === "inherit" ? null : { itemId: "R1", path },
        } satisfies EffectiveAuth;
      },
    } satisfies Partial<Transport>,
  };
}

/** Aperçu d'import de test : deux requêtes dans un dossier, un rapport. */
export function importSummary(extra: Partial<ImportSummary> = {}): ImportSummary {
  return {
    format: "postman",
    name: "Imported",
    collections: 1,
    requests: 2,
    nodes: [
      { depth: 0, kind: "folder", name: "Users", method: null },
      { depth: 1, kind: "request", name: "List users", method: "GET" },
      { depth: 1, kind: "request", name: "Create user", method: "POST" },
    ],
    environments: ["Prod"],
    automations: [],
    missing: [],
    files: [],
    secrets: 1,
    approximations: [{ location: "/Users/Create user", code: "scripts-kept", args: {} }],
    ignored: [{ location: "/Form", code: "body-unsupported", args: { mode: "x" } }],
    ...extra,
  };
}

/** Transport factice pour les tests : recherche par sous-chaîne, paramètres en mémoire. */
export function fakeTransport(overrides: Partial<Transport> = {}): Transport {
  return {
    feedbackInfo: async (language) => ({ version: "1.2.3", system: "Windows x86_64", language }),
    feedbackCheck: async () => [],
    feedbackSend: async () => ({ ticket: "UF-ABCD-2345" }),
    appInfo: async () => ({ name: "u-fetch", version: "1.2.3", systemLanguage: "en" }),
    uiReady: async () => {},
    readBody: async () => new Response(null, { status: 404 }),
    frame: "about:blank",
    systemFonts: async () => ["Arial", "Segoe UI"],
    paletteSearch: async (query, items) =>
      items.flatMap((item, index): Match[] => {
        const at = item.toLowerCase().indexOf(query.toLowerCase());
        if (at < 0) return [];
        const positions = Array.from({ length: query.length }, (_, i) => at + i);
        return [{ index, score: 0, positions }];
      }),
    openWindow: async () => null,
    themesList: async (): Promise<ThemeInfo[]> =>
      SCHEMES.map((id) => ({
        id,
        name: id,
        source: "builtin",
        dark: id.includes("dark"),
        extends: null,
      })),
    themeGet: async (name) => themeOf(name),
    themeSave: async (name, theme) => ({
      id: name,
      name: theme.name ?? name,
      source: "user",
      dark: true,
      extends: null,
    }),
    themeDelete: async () => null,
    themeExport: async () => "",
    themeImportVscode: async () => themeOf("u-fetch-dark"),
    themeSchema: async () => "",
    onThemesChanged: async () => {},
    agentServerSync: async () => null,
    onAgentEvent: async () => {},
    onGitAsk: async () => {},
    gitAskAnswer: async () => {},
    agentServerAnswer: async () => {},
    agentCalls: async () => [],
    assistantStatus: async () => ({
      enabled: false,
      configured: false,
      provider: null,
      model: null,
      hasKey: false,
    }),
    assistantSend: async () => ({
      text: "",
      proposals: [],
      steps: 0,
      inputTokens: 0,
      outputTokens: 0,
      stopped: "done",
    }),
    assistantApply: async () => {},
    mockStart: async () => {
      throw { code: "mock-bind-failed", args: { address: "127.0.0.1:4011", message: "" } };
    },
    mockStop: async () => {},
    mockInfo: async () => null,
    mockRequests: async () => [],
    captureStatus: async () => ({ url: null, caInstalled: false }),
    captureStart: async () => {
      throw { code: "proxy-bind-failed", args: { address: "127.0.0.1:8899", message: "" } };
    },
    captureStop: async () => ({ url: null, caInstalled: false }),
    captureList: async () => null,
    captureDetail: async () => {
      throw { code: "proxy-capture-unknown", args: {} };
    },
    captureClear: async () => {},
    captureImport: async () => {
      throw { code: "proxy-capture-unknown", args: {} };
    },
    captureExport: async () => false,
    captureCaSave: async () => false,
    captureCaInstall: async () => ({ url: null, caInstalled: true }),
    captureCaUninstall: async () => ({ url: null, caInstalled: false }),
    pluginsList: async () => [],
    pluginPick: async () => null,
    pluginInstall: async () => [],
    pluginEnable: async () => [],
    pluginUninstall: async () => [],
    pluginExporters: async () => [],
    ...fakeSettings().transport,
    ...fakeCollections().transport,
    ...fakeTrees().transport,
    ...fakeRequests().transport,
    ...fakeVariables().transport,
    oauthTokenStatus: async () => null,
    oauthTokenObtain: async () => ({
      key: "R1/a",
      path: null,
      expiresAt: null,
      scope: null,
      renewable: false,
      claims: null,
    }),
    oauthTokenCancel: async () => {},
    oauthTokenRevoke: async () => null,
    oauthTokensList: async () => [],
    oauthTokenDelete: async () => true,
    codegen: async () => "curl 'https://example.test/'",
    codegenGenerators: async () =>
      [
        "curl",
        "fetch",
        "python-requests",
        "wget",
        "httpie",
        "powershell",
        "axios",
        "node-http",
        "python-httpx",
        "go",
        "java-okhttp",
        "java-httpclient",
        "csharp-httpclient",
        "csharp-restsharp",
        "php-guzzle",
        "php-curl",
        "ruby",
        "rust-reqwest",
        "swift",
        "kotlin-okhttp",
        "dart-http",
        "c-curl",
        "graphql-apollo",
        "graphql-urql",
        "graphql-gql",
      ].map((code) => ({ code, label: null })),
    itemContext: async () => ({
      address: "",
      auth: { kind: "none", origin: null },
      headers: [],
      remarks: [],
    }),
    itemUsages: async () => [],
    notesList: async () => [],
    noteSave: async () => "N1",
    noteDelete: async () => null,
    gitPeople: async () => [],
    folderDocs: async () => "",
    folderDocsSave: async () => null,
    responseLines: async () => ({ view: "raw", lines: 0, bytes: 0 }),
    responseFormatted: async function (this: Transport, execId: number, format: BodyFormat) {
      const text = await (await this.readBody(`/body/${execId}`)).text();
      const unit = { "spaces-2": "  ", "spaces-4": "    ", tab: "\t" }[format.indent];
      try {
        return JSON.stringify(JSON.parse(text), null, unit);
      } catch {
        return text;
      }
    },
    responseGraphql: async () => null,
    responseXml: async () => null,
    responsePage: async () => null,
    responseInspection: async () => null,
    soapDescribe: async () => ({ doc: null, services: [], missing: [] }),
    soapGenerate: async () => "<Envelope/>",
    soapValidate: async () => [],
    soapHints: async () => [],
    grpcDescribe: async () => null,
    grpcMessage: async () => null,
    grpcSaveSchema: async () => "protos/services.protoset",
    xmlFormat: async (text) => text,
    graphqlSchema: async () => "type Query { ok: Boolean }",
    graphqlValidate: async () => [],
    graphqlSelection: async () => null,
    graphqlEdit: async (_schema, query) => query,
    graphqlSaveSchema: async (_collectionId, name) => `specs/${name}.graphql`,
    responseSave: async () => true,
    importPickFile: async () => null,
    importText: async (name) => importSummary({ name }),
    importUrl: async () => importSummary(),
    importFetch: async () => importSummary(),
    importApply: async () => ({ collections: [], folder: "collection/imported/_folder.yaml" }),
    collectionExport: async () => ({ path: "/exports/shop.json", approximations: [], ignored: [] }),
    specList: async () => ({ links: [], files: [] }),
    specRead: async () => "",
    specSave: async () => null,
    specLink: async () => null,
    specCheck: async () => ({ diagnostics: [], outline: [] }),
    specComplete: async () => [],
    specSyncPreview: async () => [],
    specSyncApply: async () => ({ added: 0, modified: 0, removed: 0 }),
    specUpdate: async () => ({
      path: "specs/shop.yaml",
      text: "",
      exists: true,
      changes: [],
      ignored: [],
    }),
    curlToRequest: async () => ({}),
    historyQuery: async () => [],
    historyGet: async () => null,
    historyClear: async () => 0,
    historyReplay: async () => 0,
    historySave: async (_collectionId, _id, _parent, name) => `collection/${name}.req.yaml`,
    historyDiff: async () => "",
    responseDiff: async (_collectionId, _a, _b, _ignores, _byId, onChange) => {
      onChange({
        path: "$['b']",
        field: "$['b']",
        name: null,
        rest: "",
        kind: "modified",
        before: "ancien",
        after: "nouveau",
        patch: null,
        additions: 0,
        deletions: 0,
      });
      return { format: "json", changes: 1 };
    },
    responseDiffIgnores: async () => [],
    responseDiffIgnoreAdd: async () => [],
    responseDiffIgnoreRemove: async () => [],
    responseDiffIgnoresSet: async () => [],
    matrixSend: async () => [],
    cookiesList: async () => [],
    cookieSet: async () => [],
    cookieDelete: async () => [],
    cookiesClear: async () => [],
    cookiesImport: async () => [],
    cookiesExport: async () => "",
    gitOverview: async () => ({
      branch: null,
      upstream: null,
      ahead: 0,
      behind: 0,
      dirtyCount: 0,
      lastCommit: null,
      operation: null,
    }),
    gitStatus: async () => [],
    gitLog: async () => [],
    gitGraph: async () => ({ commits: [], lanes: [] }),
    gitCommitDiff: async () => [],
    gitBranches: async () => [],
    gitStage: async () => ({}) as GitOverview,
    gitUnstage: async () => ({}) as GitOverview,
    gitDiscard: async () => ({}) as GitOverview,
    gitCommit: async () => ({}) as GitOverview,
    gitSwitch: async () => ({}) as GitOverview,
    gitBranchCreate: async () => ({}) as GitOverview,
    gitBranchDelete: async () => ({}) as GitOverview,
    gitMerge: async () => ({}) as GitOverview,
    gitFetch: async () => ({}) as GitOverview,
    gitPull: async () => ({}) as GitOverview,
    gitPush: async () => ({}) as GitOverview,
    gitStashPush: async () => ({}) as GitOverview,
    gitStashPop: async () => ({}) as GitOverview,
    gitStashDrop: async () => ({}) as GitOverview,
    gitCompare: async () => [],
    gitConflicts: async () => [],
    gitResolve: async () => null,
    gitContinue: async () => null,
    gitAbort: async () => null,
    gitDriverInstalled: async () => true,
    gitDriverInstall: async () => null,
    secretScan: async () => ({ findings: [], files: 0 }),
    secretScanAllow: async () => [],
    secretConvert: async () => ({}) as Converted,
    gitFileDiff: async () => ({ path: "", staged: false, binary: false, hunks: [] }),
    gitStageLines: async () => ({}) as GitOverview,
    gitCheckout: async () => ({}) as GitOverview,
    gitBranchAt: async () => ({}) as GitOverview,
    gitCherryPick: async () => ({}) as GitOverview,
    gitRevert: async () => ({}) as GitOverview,
    gitReset: async () => ({}) as GitOverview,
    gitResetPreview: async () => ({
      target: "",
      short: "",
      message: "",
      date: 0,
      files: [],
      additions: 0,
      deletions: 0,
      commitsRemoved: 0,
      commitsRestored: 0,
      operation: "",
    }),
    gitReflog: async () => [],
    gitUndoPreview: async () => ({
      target: "",
      short: "",
      message: "",
      date: 0,
      files: [],
      additions: 0,
      deletions: 0,
      commitsRemoved: 0,
      commitsRestored: 0,
      operation: "",
    }),
    gitUndo: async () => ({}) as GitOverview,
    gitReflogPreview: async () => ({
      target: "",
      short: "",
      message: "",
      date: 0,
      files: [],
      additions: 0,
      deletions: 0,
      commitsRemoved: 0,
      commitsRestored: 0,
      operation: "",
    }),
    gitReflogRestore: async () => ({}) as GitOverview,
    gitTags: async () => [],
    gitTagCreate: async () => ({}) as GitOverview,
    gitTagDelete: async () => ({}) as GitOverview,
    gitTagPush: async () => ({}) as GitOverview,
    gitTagDeleteRemote: async () => ({}) as GitOverview,
    gitBranchRename: async () => ({}) as GitOverview,
    gitBranchUnmerged: async () => 0,
    gitBranchDeleteRemote: async () => ({}) as GitOverview,
    gitSetUpstream: async () => ({}) as GitOverview,
    gitRebase: async () => ({}) as GitOverview,
    gitRebasePlan: async () => [],
    gitRebasePreview: async () => ({ commits: [], dropped: [] }),
    gitRebaseInteractive: async () => ({}) as GitOverview,
    gitRemoteBranches: async () => [],
    gitRemotes: async () => [],
    gitRemoteAdd: async () => ({}) as GitOverview,
    gitRemoteSet: async () => ({}) as GitOverview,
    gitRemoteRemove: async () => ({}) as GitOverview,
    gitPushForceWithLease: async () => ({}) as GitOverview,
    gitStashList: async () => [],
    gitStashShow: async () => "",
    gitStashApply: async () => ({}) as GitOverview,
    gitReadIgnore: async () => "",
    gitWriteIgnore: async () => ({}) as GitOverview,
    gitExtras: async () => ({ lfs: false, submodules: [] }),
    gitCommitUrl: async () => null,
    gitBranchUrl: async () => null,
    openExternal: async () => null,
    itemHistory: async () => [],
    itemCompare: async () => ({ before: null, after: null, changes: null }),
    itemRestore: async () => null,
    fieldBlame: async () => [],
    runStart: async () => "RUN",
    runCancel: async () => {},
    runReport: async () => "",
    runPickData: async () => null,
    loadState: async () => ({ saved: [], past: [] }),
    loadSave: async () => "loads/test.load.yaml",
    loadDelete: async () => {},
    loadStart: async () => "LOAD",
    loadCompare: async () => ({ rows: [], regressions: 0 }),
    loadExport: async () => "",
    loadK6: async () => "",
    watchStart: async () => "WATCH",
    watchStop: async () => {},
    watchHistory: async () => [],
    automationRead: async (_collectionId, path) => {
      throw { code: "item-unknown", args: { path } };
    },
    automationSave: async () => null,
    automationCheck: async () => null,
    automationRun: async () => {
      throw { code: "automation-empty", args: {} };
    },
    automationControl: async () => {},
    automationRuns: async () => [],
    automationResponse: async () => null,
    automationResumable: async () => null,
    outputTracked: async () => false,
    outputIgnore: async () => null,
    ...overrides,
  };
}

/** Violations `axe-core` du DOM rendu (contraste exclu : jsdom ne calcule pas les styles). */
export async function axeViolations(root: Element): Promise<string[]> {
  const results = await axe.run(root, { rules: { "color-contrast": { enabled: false } } });
  return results.violations.map(
    (v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`,
  );
}
