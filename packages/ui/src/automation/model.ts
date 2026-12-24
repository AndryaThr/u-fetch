import type { AnyRequestDraft } from "../request/model";

/** Brouillon d'automatisation échangé avec le cœur (même forme que le YAML, en JSON). */
export interface AutomationDraft {
  format: number;
  id: string;
  name: string;
  inputs?: InputDraft[];
  defaults?: TimingDraft & { onError?: OnError };
  maxDurationMs?: number;
  steps: StepDraft[];
  outputs?: OutputDraft[];
  [key: string]: unknown;
}

export interface InputDraft {
  name: string;
  description?: string;
  default?: string;
  secret?: boolean;
}

export type OnError = "stop" | "continue";
export type DelayDraft = number | { min: number; max: number };

export interface TimingDraft {
  delayMs?: DelayDraft;
  timeoutMs?: number;
  connectTimeoutMs?: number;
  rateLimit?: { requests: number; perSeconds: number };
}

export interface ExtractorDraft {
  from: ExtractFrom;
  path?: string;
  xpath?: string;
  name?: string;
  pattern?: string;
  group?: number;
  code?: string;
  default?: string;
  secret?: boolean;
  saveTo?: "environment";
}

export const EXTRACT_FROM = ["body", "header", "cookie", "status", "regex", "script"] as const;
export type ExtractFrom = (typeof EXTRACT_FROM)[number];

export interface RetryDraft {
  max: number;
  backoffMs?: number;
  factor?: number;
  onStatus?: number[];
  onTimeout?: boolean;
}

export type PatchDraft = Record<string, unknown>;

export const LOOP_MODES = ["forEach", "times", "while", "until"] as const;
export type LoopMode = (typeof LOOP_MODES)[number];
export type LoopError = "stop" | "skip" | "retry";

/** Boucle : un seul de `forEach`, `times`, `while` et `until`. */
export interface LoopDraft {
  /** Expression, liste écrite ou fichier de la collection. */
  forEach?: string | unknown[] | { file: string };
  as?: string;
  times?: number;
  while?: string;
  until?: string;
  maxIterations?: number;
  delayMs?: DelayDraft;
  breakWhen?: string;
  onError?: LoopError;
  /** Itérations simultanées (plan 58) ; ignoré au-delà de 1 avec `breakWhen`/`until`. */
  concurrency?: number;
  [key: string]: unknown;
}

export const loopMode = (loop: LoopDraft | undefined): LoopMode | undefined =>
  LOOP_MODES.find((mode) => loop?.[mode] !== undefined);

export const PAGINATE_TYPES = [
  "page",
  "offset",
  "cursor",
  "link-header",
  "next-url",
  "relay",
] as const;
export type PaginateType = (typeof PAGINATE_TYPES)[number];

export interface PaginateDraft {
  type: PaginateType;
  param?: string;
  start?: number;
  step?: number;
  limitParam?: string;
  limit?: number;
  /** JSONPath, ou extracteur complet écrit dans le fichier. */
  nextFrom?: string | ExtractorDraft;
  /** `relay` : chemin de la connexion dans `data`, et variable du curseur. */
  connection?: string;
  variable?: string;
  stopWhen?: string;
  maxPages?: number;
  [key: string]: unknown;
}

export const OUTPUT_FORMATS = ["json", "jsonl", "csv", "raw"] as const;
export type OutputFormat = (typeof OUTPUT_FORMATS)[number];
export const OUTPUT_MODES = ["overwrite", "append", "timestamped"] as const;
export type OutputMode = (typeof OUTPUT_MODES)[number];

export interface OutputDraft {
  from: string;
  file: string;
  format?: OutputFormat;
  columns?: string[];
  separator?: string;
  header?: boolean;
  mode?: OutputMode;
  perPage?: boolean;
  includeSecrets?: boolean;
  [key: string]: unknown;
}

/** Format d'une sortie, comme le cœur : demandé, sinon d'après l'extension. */
export function outputFormat({ file, format }: OutputDraft): OutputFormat | undefined {
  if (format) return format;
  const extension = /\.(\w+)$/.exec(file)?.[1]?.toLowerCase();
  if (extension === "ndjson") return "jsonl";
  return OUTPUT_FORMATS.find((name) => name === extension);
}

export type Join = "all" | "any";
export const JOINS = ["all", "any"] as const;

/** Branche conditionnelle : un `when`, ou `else: true`, et ses étapes. */
export interface BranchDraft {
  when?: string;
  else?: boolean;
  steps?: StepDraft[];
  [key: string]: unknown;
}

/** Branche d'une étape parallèle. */
export interface ParallelBranchDraft {
  steps?: StepDraft[];
  [key: string]: unknown;
}

export interface StepDraft extends TimingDraft {
  id: string;
  if?: string;
  /** Requête de la collection, modifiée par `override`… */
  request?: string;
  override?: PatchDraft;
  /** …requête propre à l'étape… */
  http?: PatchDraft;
  graphql?: PatchDraft;
  soap?: PatchDraft;
  /** …connexion temps réel propre à l'étape… */
  ws?: PatchDraft;
  sse?: PatchDraft;
  sio?: PatchDraft;
  grpc?: PatchDraft;
  mqtt?: PatchDraft;
  mcp?: PatchDraft;
  /** Connexion gardée ouverte après l'étape, ou reprise par elle. */
  connection?: string;
  actions?: Record<string, unknown>[];
  /** …ou étapes exécutées ensemble. */
  group?: { steps?: StepDraft[] };
  /** Première condition vraie, sinon `else`. */
  branch?: BranchDraft[];
  /** Branches exécutées simultanément. */
  parallel?: ParallelBranchDraft[];
  /** Jonction des branches parallèles : `all` (défaut) ou `any`. */
  join?: Join;
  loop?: LoopDraft;
  /** JSONPath des éléments cumulés dans `steps.<id>.collected`. */
  collect?: string;
  paginate?: PaginateDraft;
  outputs?: OutputDraft[];
  with?: Record<string, string>;
  delayBeforeMs?: DelayDraft;
  expect?: { status?: number[]; [key: string]: unknown };
  extract?: Record<string, ExtractorDraft>;
  retry?: RetryDraft;
  reauth?: { onStatus?: number[]; rerun: string };
  onError?: OnError;
  [key: string]: unknown;
}

/** Copie sans les champs vides (`undefined`, `""`) ; `undefined` s'il ne reste rien. */
export function compact<T extends object>(value: T): T | undefined {
  const kept = Object.entries(value).filter(([, v]) => v !== undefined && v !== "");
  return kept.length ? (Object.fromEntries(kept) as T) : undefined;
}

/** `target` avec `patch` ; un champ mis à `undefined` disparaît du fichier. */
export function withFields<T extends object>(target: T, patch: Partial<T>): T {
  return Object.fromEntries(
    Object.entries({ ...target, ...patch }).filter(([, v]) => v !== undefined),
  ) as T;
}

/** Valeurs égales, quel que soit l'ordre des clés. */
export function same(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== "object" || typeof b !== "object" || !a || !b) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const left = Object.entries(a).filter(([, v]) => v !== undefined);
  const right = new Map(Object.entries(b).filter(([, v]) => v !== undefined));
  return (
    left.length === right.size &&
    left.every(([key, v]) => right.has(key) && same(v, right.get(key)))
  );
}

const isTable = (value: unknown): value is PatchDraft =>
  typeof value === "object" && value !== null && !Array.isArray(value);
type NamedRow = PatchDraft & { name: string };
const isNamed = (value: unknown): value is NamedRow[] =>
  Array.isArray(value) && value.every((row) => isTable(row) && typeof row.name === "string");

/**
 * Applique un `override` comme le cœur (`uf_model::automation::Patch`) : tables
 * fusionnées clé par clé, listes par `name`, `null` retire un champ.
 */
export function applyPatch(base: unknown, patch: unknown): unknown {
  if (isTable(base) && isTable(patch)) {
    const out: PatchDraft = { ...base };
    for (const [key, value] of Object.entries(patch)) {
      if (value === null) delete out[key];
      else out[key] = key in out ? applyPatch(out[key], value) : value;
    }
    return out;
  }
  if (isNamed(base) && isNamed(patch)) {
    const out: unknown[] = [...base];
    const taken = new Set<number>();
    for (const row of patch) {
      const at = base.findIndex((known, i) => !taken.has(i) && known.name === row.name);
      if (at < 0) out.push(row);
      else {
        taken.add(at);
        out[at] = applyPatch(base[at], row);
      }
    }
    return out;
  }
  return patch;
}

/** Ce qui identifie un fichier de requête ne se modifie pas depuis une étape. */
const IDENTITY = ["format", "id", "name", "order"];

/** Plus petit `override` qui donne `next` à partir de `base` ; `undefined` si rien ne change. */
export function diffRequest(base: AnyRequestDraft, next: AnyRequestDraft): PatchDraft | undefined {
  const strip = (draft: AnyRequestDraft) =>
    Object.fromEntries(Object.entries(draft).filter(([key]) => !IDENTITY.includes(key)));
  return diffTable(strip(base), strip(next));
}

function diffTable(base: PatchDraft, next: PatchDraft): PatchDraft | undefined {
  const out: PatchDraft = {};
  for (const key of new Set([...Object.keys(base), ...Object.keys(next)])) {
    const [from, to] = [base[key], next[key]];
    if (same(from, to)) continue;
    // Une liste vide que l'éditeur vient de créer ne change rien.
    if (from === undefined && Array.isArray(to) && to.length === 0) continue;
    if (to === undefined || to === null) out[key] = null;
    else if (isTable(from) && isTable(to)) out[key] = diffTable(from, to) ?? {};
    else if (isNamed(from) && isNamed(to) && from.length > 0) {
      const rows = diffRows(from, to);
      if (rows.length) out[key] = rows;
    } else out[key] = to;
  }
  return Object.keys(out).length ? out : undefined;
}

/**
 * Lignes modifiées ou ajoutées. Une ligne retirée est désactivée : un `override`
 * ne peut pas supprimer un élément de liste. Les lignes de même nom se suivent
 * par rang, donc une ligne inchangée qui en précède une modifiée est gardée.
 */
function diffRows(base: NamedRow[], next: NamedRow[]): PatchDraft[] {
  const out: PatchDraft[] = [];
  for (const name of new Set([...base, ...next].map((row) => row.name))) {
    const from = base.filter((row) => row.name === name);
    const to = next.filter((row) => row.name === name);
    const rows = Array.from({ length: Math.max(from.length, to.length) }, (_, i) => {
      const [a, b] = [from[i], to[i]];
      if (!a) return b!;
      if (!b) return a.enabled === false ? { name } : { name, enabled: false };
      return { name, ...diffTable(a, b) };
    });
    // Les lignes inchangées de la fin n'ont rien à dire.
    while (rows.length && from[rows.length - 1] && Object.keys(rows.at(-1)!).length === 1) {
      rows.pop();
    }
    out.push(...rows);
  }
  return out;
}

/** Forme d'une requête propre à l'étape ; `undefined` : requête de la collection. */
export const ownForm = (step: StepDraft) =>
  (["http", "graphql", "soap"] as const).find((form) => step[form]);

/** Ce que le format exige d'une requête intégrée incomplète. */
const EMPTY = {
  http: { method: "GET" },
  graphql: { graphql: { query: "" } },
  soap: { soapVersion: "1.1", envelope: "" },
};

/** Requête d'une étape telle qu'elle sera envoyée. */
export function requestOf(
  automation: AutomationDraft,
  step: StepDraft,
  base: AnyRequestDraft | undefined,
): AnyRequestDraft | undefined {
  const form = ownForm(step);
  if (form) {
    const own = step[form] as Partial<AnyRequestDraft>;
    // Même identifiant que le cœur, pour les jetons OAuth 2 de l'étape.
    return {
      format: 1,
      name: step.id,
      ...EMPTY[form],
      url: "",
      ...own,
      id: `${automation.id}/${step.id}`,
    } as AnyRequestDraft;
  }
  if (!base) return undefined;
  return step.override ? (applyPatch(base, step.override) as AnyRequestDraft) : base;
}

/** Requête intégrée : le brouillon sans ce qui identifie un fichier. */
export function inlineOf(draft: AnyRequestDraft, keepName: boolean): PatchDraft {
  const { format: _format, id: _id, order: _order, name, ...rest } = draft;
  return keepName && name ? { name, ...rest } : rest;
}

/** Nom utilisable comme identifiant d'étape ou de sortie, distinct de `taken`. */
export function uniqueId(text: string, taken: readonly string[], fallback: string): string {
  const slug =
    text
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .replace(/[^A-Za-z0-9_]+/g, "-")
      .replace(/^-+|-+$/g, "") || fallback;
  let id = slug;
  for (let n = 2; taken.includes(id); n++) id = `${slug}-${n}`;
  return id;
}

/** Renomme une étape et tout ce qui la cite (`{{steps.<id>.…}}`, `uf.steps.<id>`, `rerun`). */
export function renameStep(draft: AutomationDraft, from: string, to: string): AutomationDraft {
  const cited = new RegExp(`\\bsteps\\.${from.replace(/[^\w-]/g, "\\$&")}(?![\\w-])`, "g");
  const visit = (value: unknown): unknown => {
    if (typeof value === "string") return value.replace(cited, () => `steps.${to}`);
    if (Array.isArray(value)) return value.map(visit);
    if (!isTable(value)) return value;
    return Object.fromEntries(Object.entries(value).map(([key, v]) => [key, visit(v)]));
  };
  const rename = (step: StepDraft): StepDraft => {
    const next = { ...step };
    if (next.id === from) next.id = to;
    if (next.reauth?.rerun === from) next.reauth = { ...next.reauth, rerun: to };
    if (next.group) next.group = { ...next.group, steps: next.group.steps?.map(rename) };
    if (next.branch) {
      next.branch = next.branch.map((branch) => ({
        ...branch,
        steps: branch.steps?.map(rename),
      }));
    }
    if (next.parallel) {
      next.parallel = next.parallel.map((branch) => ({
        ...branch,
        steps: branch.steps?.map(rename),
      }));
    }
    return next;
  };
  const next = { ...draft, steps: (visit(draft.steps) as StepDraft[]).map(rename) };
  if (draft.outputs) next.outputs = visit(draft.outputs) as OutputDraft[];
  return next;
}

/** Étape et sa place : groupe qui la contient (`undefined` : premier niveau) et rang. */
export interface Placed {
  step: StepDraft;
  parent?: string;
  index: number;
}

/** Identifiant de la liste d'étapes d'une branche, pour `flatten` et `changeList`. */
export const branchParent = (id: string, kind: "branch" | "parallel", index: number) =>
  `${id}#${kind}${index}`;

function branchSlot(parent: string) {
  const match = /^(.*)#(branch|parallel)(\d+)$/.exec(parent);
  if (!match) return undefined;
  return {
    id: match[1]!,
    kind: match[2] as "branch" | "parallel",
    index: Number(match[3]),
  };
}

/** Étapes dans l'ordre d'exécution, celles des groupes et branches juste après leur parent. */
export function flatten(steps: readonly StepDraft[], parent?: string): Placed[] {
  return steps.flatMap((step, index) => [
    { step, parent, index },
    ...flatten(step.group?.steps ?? [], step.id),
    ...(step.branch ?? []).flatMap((branch, at) =>
      flatten(branch.steps ?? [], branchParent(step.id, "branch", at)),
    ),
    ...(step.parallel ?? []).flatMap((branch, at) =>
      flatten(branch.steps ?? [], branchParent(step.id, "parallel", at)),
    ),
  ]);
}

/** Remplace la liste de premier niveau, celle d'un groupe ou d'une branche `parent`. */
function changeList(
  steps: readonly StepDraft[],
  parent: string | undefined,
  change: (list: StepDraft[]) => StepDraft[],
): StepDraft[] {
  if (parent === undefined) return change([...steps]);
  const slot = branchSlot(parent);
  return steps.map((step) => {
    if (slot) {
      if (step.id !== slot.id) return step;
      const list = step[slot.kind];
      if (!list?.[slot.index]) return step;
      const branches = list.map((branch, at) =>
        at === slot.index ? { ...branch, steps: change([...(branch.steps ?? [])]) } : branch,
      );
      return { ...step, [slot.kind]: branches };
    }
    if (step.id === parent) {
      if (!step.group) return step;
      return {
        ...step,
        group: { ...step.group, steps: change([...(step.group.steps ?? [])]) },
      };
    }
    let next: StepDraft = step;
    if (step.group) {
      next = {
        ...next,
        group: { ...step.group, steps: changeList(step.group.steps ?? [], parent, change) },
      };
    }
    if (step.branch) {
      next = {
        ...next,
        branch: step.branch.map((branch) => ({
          ...branch,
          steps: changeList(branch.steps ?? [], parent, change),
        })),
      };
    }
    if (step.parallel) {
      next = {
        ...next,
        parallel: step.parallel.map((branch) => ({
          ...branch,
          steps: changeList(branch.steps ?? [], parent, change),
        })),
      };
    }
    return next;
  });
}

export const replaceStep = (steps: readonly StepDraft[], id: string, next: StepDraft) => {
  const place = flatten(steps).find((p) => p.step.id === id);
  return changeList(steps, place?.parent, (list) => list.map((s) => (s.id === id ? next : s)));
};

export const insertStep = (
  steps: readonly StepDraft[],
  added: StepDraft,
  parent: string | undefined,
  at: number,
) => changeList(steps, parent, (list) => [...list.slice(0, at), added, ...list.slice(at)]);

export const removeStep = (steps: readonly StepDraft[], id: string) => {
  const place = flatten(steps).find((p) => p.step.id === id);
  return changeList(steps, place?.parent, (list) => list.filter((s) => s.id !== id));
};

/**
 * Déplace une étape avant celle de rang `at` du groupe `parent` (sa longueur :
 * à la fin). Un groupe n'entre pas en lui-même.
 */
export function moveStep(
  steps: readonly StepDraft[],
  id: string,
  parent: string | undefined,
  at: number,
): StepDraft[] {
  const place = flatten(steps).find((p) => p.step.id === id);
  const inside = place && flatten([place.step]).map((p) => p.step);
  if (
    !place ||
    inside?.some((step) => step.id === parent) ||
    (parent !== undefined && parent.startsWith(`${place.step.id}#`))
  ) {
    return [...steps];
  }
  const shift = place.parent === parent && place.index < at ? 1 : 0;
  return insertStep(removeStep(steps, id), place.step, parent, at - shift);
}

/** Copie d'une étape : elle et ses sous-étapes prennent des identifiants libres. */
export function copyStep(step: StepDraft, taken: readonly string[]): StepDraft {
  const used = [...taken];
  let draft: AutomationDraft = { format: 1, id: "", name: "", steps: [step] };
  for (const { step: known } of flatten([step])) {
    const id = uniqueId(known.id, used, "step");
    used.push(id);
    draft = renameStep(draft, known.id, id);
  }
  return draft.steps[0]!;
}

/** Valeurs d'une liste écrite : à virgules, ou en JSON si elles ne s'y prêtent pas. */
export const formatList = (list: unknown[] | undefined): string => {
  const plain = list?.every(
    (item) =>
      typeof item === "number" ||
      (typeof item === "string" && item.trim() === item && !/^$|^\[|,/.test(item)),
  );
  return plain ? list!.join(", ") : list?.length ? JSON.stringify(list) : "";
};

export function parseList(text: string): unknown[] | undefined {
  if (!text.trim().startsWith("[")) {
    return text
      .split(",")
      .map((item) => item.trim())
      .filter(Boolean);
  }
  try {
    const list: unknown = JSON.parse(text);
    return Array.isArray(list) ? list : undefined;
  } catch {
    return undefined;
  }
}

/** Durée fixe (`500`) ou intervalle (`500-900`) saisi à la main. */
export function parseDelay(text: string): DelayDraft | undefined {
  const [, min, max] = /^\s*(\d+)\s*(?:-\s*(\d+)\s*)?$/.exec(text) ?? [];
  if (min === undefined) return undefined;
  return max === undefined ? Number(min) : { min: Number(min), max: Number(max) };
}

export const formatDelay = (delay: DelayDraft | undefined) =>
  delay === undefined
    ? ""
    : typeof delay === "number"
      ? String(delay)
      : `${delay.min}-${delay.max}`;

/** Statuts séparés par des virgules ou des espaces. */
export function parseStatuses(text: string): number[] | undefined {
  const list = text
    .split(/[\s,;]+/)
    .flatMap((part) => (/^\d{3}$/.test(part) ? [Number(part)] : []));
  return list.length ? list : undefined;
}

export interface Leaf {
  path: string;
  /** Dernière clé du chemin, pour nommer la sortie. */
  key: string;
  value: string;
}

/** Valeurs d'une réponse JSON, avec leur JSONPath ; `max` au plus. */
export function leavesOf(value: unknown, max = 500): Leaf[] {
  const out: Leaf[] = [];
  const visit = (node: unknown, path: string, key: string) => {
    if (out.length >= max) return;
    if (Array.isArray(node)) node.forEach((item, i) => visit(item, `${path}[${i}]`, key));
    else if (isTable(node)) {
      for (const [name, item] of Object.entries(node)) {
        const plain = /^[A-Za-z_]\w*$/.test(name);
        const quoted = name.replace(/\\/g, "\\\\").replace(/'/g, "\\'");
        visit(item, plain ? `${path}.${name}` : `${path}['${quoted}']`, name);
      }
    } else out.push({ path, key, value: String(node) });
  };
  visit(value, "$", "body");
  return out;
}
