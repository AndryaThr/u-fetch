import type { IndexEntry, JsonValue } from "../bindings";

/** Palier du formulaire. */
export interface StageForm {
  duration: string;
  target: string;
}

/** Test de charge tel qu'il est saisi ; un champ vide est absent du fichier. */
export interface LoadForm {
  name: string;
  scenario: string;
  /** Débit fixe, ou utilisateurs virtuels en boucle. */
  pace: "users" | "rate";
  vus: string;
  rate: string;
  length: "duration" | "iterations" | "stages";
  duration: string;
  iterations: string;
  stages: readonly StageForm[];
  /** En pourcentage ; les fichiers gardent une part entre 0 et 1. */
  maxErrorRate: string;
  maxP50Ms: string;
  maxP90Ms: string;
  maxP99Ms: string;
  minRps: string;
  message: string;
}

export const ALL = "collection";

export const emptyForm = (name: string): LoadForm => ({
  name,
  scenario: ALL,
  pace: "users",
  vus: "10",
  rate: "100",
  length: "duration",
  duration: "10",
  iterations: "100",
  stages: [{ duration: "10", target: "10" }],
  maxErrorRate: "",
  maxP50Ms: "",
  maxP90Ms: "",
  maxP99Ms: "",
  minRps: "",
  message: "",
});

type Fields = Record<string, JsonValue>;
const fields = (value: JsonValue | undefined): Fields =>
  value && typeof value === "object" && !Array.isArray(value) ? (value as Fields) : {};
const text = (value: JsonValue | undefined, fallback = ""): string =>
  typeof value === "number" || typeof value === "string" ? String(value) : fallback;
/** Sans les décimales parasites de `0.07 * 100`. */
const scaled = (value: number, by: number) => Number((value * by).toPrecision(12));

export function toForm(draft: JsonValue): LoadForm {
  const test = fields(draft);
  const limits = fields(test.thresholds);
  const base = emptyForm(text(test.name));
  const stages = Array.isArray(test.stages) ? test.stages.map(fields) : [];
  return {
    ...base,
    scenario: text(test.scenario, ALL),
    pace: test.rate === undefined ? "users" : "rate",
    vus: text(test.vus, "1"),
    rate: text(test.rate, base.rate),
    length:
      stages.length > 0 ? "stages" : test.iterations === undefined ? "duration" : "iterations",
    duration: text(test.durationSecs, base.duration),
    iterations: text(test.iterations, base.iterations),
    stages:
      stages.length > 0
        ? stages.map((stage) => ({
            duration: text(stage.durationSecs),
            target: text(stage.target),
          }))
        : base.stages,
    maxErrorRate:
      typeof limits.maxErrorRate === "number" ? String(scaled(limits.maxErrorRate, 100)) : "",
    maxP50Ms: text(limits.maxP50Ms),
    maxP90Ms: text(limits.maxP90Ms),
    maxP99Ms: text(limits.maxP99Ms),
    minRps: text(limits.minRps),
    message: text(fields(test.realtime).message),
  };
}

/**
 * Brouillon à enregistrer ou à lancer. `known` : le fichier d'origine, dont les
 * champs absents du formulaire (environnement, threads…) sont gardés.
 */
export function toDraft(form: LoadForm, known: JsonValue | undefined): JsonValue {
  const { stages: _s, durationSecs: _d, iterations: _i, rate: _r, ...rest } = fields(known);
  const draft: Fields = {
    format: 1,
    id: "",
    ...rest,
    name: form.name.trim(),
    scenario: form.scenario,
    vus: Number(form.vus),
  };
  if (form.pace === "rate") draft.rate = Number(form.rate);
  if (form.length === "duration") draft.durationSecs = Number(form.duration);
  if (form.length === "iterations") draft.iterations = Number(form.iterations);
  if (form.length === "stages") {
    draft.stages = form.stages.map((stage) => ({
      durationSecs: Number(stage.duration),
      target: Number(stage.target),
    }));
  }
  const limits = { ...fields(rest.thresholds) };
  for (const key of ["maxErrorRate", "maxP50Ms", "maxP90Ms", "maxP99Ms", "minRps"] as const) {
    const value = form[key].trim();
    if (value === "") delete limits[key];
    else limits[key] = key === "maxErrorRate" ? scaled(Number(value), 0.01) : Number(value);
  }
  if (Object.keys(limits).length > 0) draft.thresholds = limits;
  else delete draft.thresholds;
  const realtime = { ...fields(rest.realtime) };
  if (form.message.trim() === "") delete realtime.message;
  else realtime.message = form.message;
  if (Object.keys(realtime).length > 0) draft.realtime = realtime;
  else delete draft.realtime;
  return draft;
}

const HTTP: ReadonlySet<string> = new Set(["request", "soap", "graphql", "llm"]);

/** Ce qu'un test peut envoyer, groupé pour la liste. */
export function scenarios(entries: readonly IndexEntry[]) {
  const of = (keep: (entry: IndexEntry) => boolean) => entries.filter(keep);
  return {
    folders: of((entry) => entry.kind === "folder" && Boolean(entry.parent)),
    requests: of((entry) => HTTP.has(entry.kind) || entry.kind === "ws" || entry.kind === "sse"),
    automations: of((entry) => entry.kind === "automation"),
  };
}
