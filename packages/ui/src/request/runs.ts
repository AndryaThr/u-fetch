import type { CoreError, ExecEvent, ScriptReport } from "../bindings";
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
  /** Écriture directe dans un fichier ; `location` une fois complet. */
  saving?: { name: string; location?: string };
  /** Dernière action refusée (suite, enregistrement) ; la réponse reste affichée. */
  notice?: CoreError;
}

type Current = { id?: number; cancelled: boolean };

export interface Run {
  state: Accessor<RunState>;
  /** `save` : écrit la réponse dans un fichier, choisi dès que son nom est connu. */
  send(path: string, draft: AnyRequestDraft, save?: boolean): void;
  /** Reçoit le gros fichier annoncé, sans l'enregistrer. */
  accept(): void;
  /** L'écrit directement dans un fichier à choisir. */
  receive(): void;
  /** Demande la suite d'une réponse interrompue. */
  resume(save: boolean): void;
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
  let current: Current | undefined;
  let session: { close(): void } | undefined;

  const patchOf = (run: Current) => (change: (state: RunState) => Partial<RunState>) => {
    if (current === run) setState((s) => ({ ...s, ...change(s) }));
  };

  /** Répond à la question posée avant un gros fichier, en l'écrivant dans un fichier. */
  const receive = (run: Current) => {
    const { large } = state().response;
    if (!large || run.id === undefined) return;
    const patch = patchOf(run);
    patch((s) => ({
      response: { ...s.response, large: undefined },
      saving: { name: large.name },
      notice: undefined,
    }));
    transport.requestReceive(run.id, large.name).then(
      (location) =>
        patch((s) =>
          location === null
            ? // Aucun fichier choisi : la question reste posée.
              { response: { ...s.response, large }, saving: undefined }
            : { saving: { name: large.name, location } },
        ),
      (error: CoreError) =>
        patch((s) => ({
          saving: undefined,
          // L'envoi interrompu s'explique déjà.
          notice: error.code === "request-cancelled" ? s.notice : error,
        })),
    );
  };

  /** Suit un envoi lancé par `start` ; `save` répond seul à la question. */
  const follow = (
    start: (
      onEvent: (event: ExecEvent) => void,
      onScripts: (report: ScriptReport) => void,
    ) => Promise<number>,
    save: boolean,
    /** Ce qui reste affiché si rien n'arrive. */
    fallback?: RunState,
  ) => {
    const run: Current = { cancelled: false };
    current = run;
    const patch = patchOf(run);
    const asked = () => {
      if (save && run.id !== undefined && state().response.large) {
        save = false;
        receive(run);
      }
    };
    setState({ response: { phase: "sending", stages: {} }, reports: [] });
    start(
      (event) => {
        if (current !== run) return;
        if (fallback && (event.event === "failed" || event.event === "cancelled")) {
          const notice = event.event === "failed" ? event.error : undefined;
          patch(() => ({ ...fallback, saving: undefined, notice }));
          return;
        }
        patch((s) => ({ response: reduceResponse(s.response, event) }));
        if (event.event === "large") asked();
      },
      (report) => patch((s) => ({ reports: [...s.reports, report] })),
    )
      .then((id) => {
        run.id = id;
        const settled = fallback && state().execId === fallback.execId;
        if (!settled) patch(() => ({ execId: id }));
        asked();
        // Annulé avant que l'identifiant soit connu.
        if (run.cancelled) transport.requestCancel(id).catch(() => {});
      })
      .catch((error: CoreError) => {
        if (fallback) {
          patch(() => ({ ...fallback, notice: error }));
          return;
        }
        const name = error.code === "secret-missing" ? error.args.name : undefined;
        patch(() => ({
          response: { phase: "failed", stages: {}, error },
          missingSecret: typeof name === "string" && name ? name : undefined,
        }));
      });
  };

  return {
    state,
    send: (path, draft, save = false) =>
      follow(
        (onEvent, onScripts) =>
          transport.requestSend(collectionId, path, draft, save, onEvent, onScripts),
        save,
      ),
    accept() {
      if (current?.id === undefined || !state().response.large) return;
      patchOf(current)((s) => ({ response: { ...s.response, large: undefined } }));
      transport.requestAccept(current.id).catch(() => {});
    },
    receive() {
      if (current) receive(current);
    },
    resume(save) {
      const before = state();
      const { execId } = before;
      if (execId === undefined) return;
      follow(
        (onEvent, onScripts) => transport.requestContinue(execId, save, onEvent, onScripts),
        save,
        before,
      );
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
