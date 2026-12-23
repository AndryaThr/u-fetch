import type { CoreError, ScriptReport } from "../bindings";
import { createSignal, type Accessor } from "../reactive";
import type { Transport } from "../transport";
import type { AnyRequestDraft } from "./model";
import { initialResponse, reduceResponse, type ResponseViewState } from "./response";

/** Dernier envoi d'une requête. */
export interface RunState {
  response: ResponseViewState;
  execId?: number;
  reports: readonly ScriptReport[];
  /** Secret à saisir avant de renvoyer. */
  missingSecret?: string;
}

export interface Run {
  state: Accessor<RunState>;
  send(path: string, draft: AnyRequestDraft): void;
  cancel(): void;
  dismissSecret(): void;
  /** Session temps réel de la requête (plan 41), créée une fois par sa vue, chargée à la demande. */
  session<T extends { close(): void }>(create: () => T): T;
  /** L'onglet est fermé. */
  close(): void;
}

function createRun(transport: Transport, collectionId: string): Run {
  const [state, setState] = createSignal<RunState>({ response: initialResponse(), reports: [] });
  // Un envoi plus récent rend muets les événements du précédent.
  let current: { id?: number; cancelled: boolean } | undefined;
  let session: { close(): void } | undefined;

  return {
    state,
    send(path, draft) {
      const run: { id?: number; cancelled: boolean } = { cancelled: false };
      current = run;
      const patch = (change: (state: RunState) => Partial<RunState>) => {
        if (current === run) setState((s) => ({ ...s, ...change(s) }));
      };
      setState({ response: { phase: "sending", stages: {} }, reports: [] });
      transport
        .requestSend(
          collectionId,
          path,
          draft,
          (event) => patch((s) => ({ response: reduceResponse(s.response, event) })),
          (report) => patch((s) => ({ reports: [...s.reports, report] })),
        )
        .then((id) => {
          run.id = id;
          patch(() => ({ execId: id }));
          // Annulé avant que l'identifiant soit connu.
          if (run.cancelled) transport.requestCancel(id).catch(() => {});
        })
        .catch((error: CoreError) => {
          const name = error.code === "secret-missing" ? error.args.name : undefined;
          patch(() => ({
            response: { phase: "failed", stages: {}, error },
            missingSecret: typeof name === "string" && name ? name : undefined,
          }));
        });
    },
    cancel() {
      if (!current) return;
      current.cancelled = true;
      if (current.id !== undefined) transport.requestCancel(current.id).catch(() => {});
    },
    session<T extends { close(): void }>(create: () => T): T {
      session ??= create();
      return session as T;
    },
    close: () => session?.close(),
    dismissSecret: () => setState((s) => ({ ...s, missingSecret: undefined })),
  };
}

/**
 * Envois par requête ouverte. Ils vivent hors des composants : changer d'onglet
 * ne perd ni la réponse, ni un envoi en cours.
 */
export function createRuns(transport: Transport) {
  const runs = new Map<string, Run>();
  const keyOf = (collectionId: string, requestId: string) => `${collectionId}:${requestId}`;
  return {
    get(collectionId: string, requestId: string): Run {
      const key = keyOf(collectionId, requestId);
      let run = runs.get(key);
      if (!run) {
        run = createRun(transport, collectionId);
        runs.set(key, run);
      }
      return run;
    },
    /** Oublie les requêtes dont l'onglet est fermé ; leur envoi en cours est annulé. */
    keep(open: readonly { collectionId: string; requestId: string }[]) {
      const kept = new Set(open.map((o) => keyOf(o.collectionId, o.requestId)));
      for (const [key, run] of runs) {
        if (kept.has(key)) continue;
        if (run.state().response.phase === "sending") run.cancel();
        run.close();
        runs.delete(key);
      }
    },
  };
}

export type Runs = ReturnType<typeof createRuns>;
