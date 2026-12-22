import type {
  AutomationAction,
  AutomationReport,
  CoreError,
  Resumable,
  StepResult,
} from "../bindings";
import { createSignal, type Accessor } from "../reactive";
import type { Transport } from "../transport";
import type { AutomationDraft } from "./model";

export type Waiting = "delay" | "retry" | "rateLimit";

export interface Iteration {
  index: number;
  count: number | null;
  /** Page d'une étape paginée, plutôt qu'itération de sa boucle. */
  page: boolean;
  /** Nombre de résultats avant elle : ceux qui suivent partent si elle est rejouée. */
  from: number;
}

/** Exécution en cours ou dernière exécution d'une automatisation. */
export interface AutomationRunState {
  running: boolean;
  /** Mise en pause demandée ; `paused` quand elle est effective. */
  pausing: boolean;
  paused: boolean;
  /** Étape en cours, ou qui attend son tour. */
  step?: { id: string; name: string; attempt: number; rerun: boolean };
  waiting?: { reason: Waiting; until: number };
  /** Itération en cours des boucles ouvertes, par étape ; rang depuis 0. */
  iterations: Readonly<Record<string, Iteration>>;
  results: readonly StepResult[];
  error?: CoreError;
  /** Exécutions enregistrées, la plus récente d'abord. */
  past: readonly AutomationReport[];
  /** Pagination interrompue que l'on peut reprendre. */
  resumable?: Resumable;
}

export interface RunOptions {
  inputs?: Record<string, string>;
  fromStep?: string;
  stepByStep?: boolean;
  /** Repart de la page où l'exécution précédente s'est interrompue. */
  resume?: boolean;
}

/** Une étape peut avoir une boucle et des pages ouvertes en même temps. */
const openKey = (step: string, page: boolean) => (page ? `${step}#page` : step);

const IDLE: AutomationRunState = {
  running: false,
  pausing: false,
  paused: false,
  iterations: {},
  results: [],
  past: [],
};

export interface AutomationRun {
  state: Accessor<AutomationRunState>;
  start(draft: AutomationDraft, options?: RunOptions): void;
  control(action: AutomationAction): void;
  /** Relit les exécutions enregistrées. */
  load(): Promise<void>;
}

function createRun(transport: Transport, collectionId: string, id: string): AutomationRun {
  const [state, setState] = createSignal<AutomationRunState>(IDLE);
  const patch = (change: Partial<AutomationRunState>) => setState((s) => ({ ...s, ...change }));
  const load = async () => {
    const [past, resumable] = await Promise.all([
      transport.automationRuns(collectionId, id),
      transport.automationResumable(collectionId, id),
    ]);
    patch({ past, resumable: resumable ?? undefined });
  };
  return {
    state,
    load,
    start(draft, { inputs = {}, fromStep, stepByStep = false, resume = false } = {}) {
      if (state().running) return;
      setState((s) => ({ ...IDLE, past: s.past, running: true, pausing: stepByStep }));
      const start = { inputs, fromStep: fromStep ?? null, stepByStep, resume };
      transport
        .automationRun(collectionId, draft as never, start, (e) => {
          if (e.event === "stepStarted") {
            patch({
              step: { id: e.step, name: e.name, attempt: e.attempt, rerun: e.rerun },
              waiting: undefined,
              paused: false,
            });
          } else if (e.event === "waiting") {
            patch({
              step: { id: e.step, name: e.step, attempt: 0, rerun: false },
              waiting: { reason: e.reason, until: e.until ?? Date.now() },
              paused: false,
            });
          } else if (e.event === "paused") {
            patch({
              step: { id: e.step, name: e.step, attempt: 0, rerun: false },
              waiting: undefined,
              paused: true,
            });
          } else if (e.event === "iteration") {
            setState((s) => {
              const key = openKey(e.step, e.page);
              const again = e.attempt > 1 ? s.iterations[key] : undefined;
              const from = again?.from ?? s.results.length;
              const iteration = { index: e.index, count: e.count ?? null, page: e.page, from };
              return {
                ...s,
                iterations: { ...s.iterations, [key]: iteration },
                results: again ? s.results.slice(0, from) : s.results,
              };
            });
          } else if (e.event === "stepDone") {
            setState((s) => {
              const key = openKey(e.result.step, e.result.summary?.pages ?? false);
              const { [key]: _closed, ...open } = s.iterations;
              return {
                ...s,
                step: undefined,
                waiting: undefined,
                iterations: e.result.summary ? open : s.iterations,
                results: [...s.results, e.result],
              };
            });
          }
        })
        // Le rapport arrive par la promesse ; les événements peuvent la suivre.
        .then((report) => patch({ results: report.steps }))
        .catch((error: CoreError) => patch({ error }))
        .then(load)
        .catch(() => {})
        .finally(() =>
          patch({
            running: false,
            pausing: false,
            paused: false,
            step: undefined,
            waiting: undefined,
            iterations: {},
          }),
        );
    },
    control(action) {
      if (!state().running) return;
      if (action === "pause") patch({ pausing: true });
      if (action === "resume") patch({ pausing: false, paused: false });
      if (action === "step") patch({ paused: false });
      transport
        .automationControl(collectionId, id, action)
        .catch((error: CoreError) => patch({ error }));
    },
  };
}

/** Exécutions par automatisation : changer d'onglet ne les interrompt pas. */
export function createAutomationRuns(transport: Transport) {
  const runs = new Map<string, AutomationRun>();
  return {
    get(collectionId: string, automationId: string): AutomationRun {
      const key = `${collectionId}:${automationId}`;
      let run = runs.get(key);
      if (!run) {
        run = createRun(transport, collectionId, automationId);
        runs.set(key, run);
      }
      return run;
    },
    /** Oublie les automatisations dont l'onglet est fermé ; celle en cours est arrêtée. */
    keep(open: readonly { collectionId: string; itemId: string }[]) {
      const kept = new Set(open.map((o) => `${o.collectionId}:${o.itemId}`));
      for (const [key, run] of runs) {
        if (kept.has(key)) continue;
        run.control("stop");
        runs.delete(key);
      }
    },
  };
}

export type AutomationRuns = ReturnType<typeof createAutomationRuns>;
