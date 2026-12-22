import { useCallback, useEffect, useRef, useState } from "react";
import type { CoreError, ScriptReport } from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import type { AnyRequestDraft } from "./model";
import { initialResponse, reduceResponse } from "./response";

export type SaveState = "pending" | "saving" | "saved" | "error";

const SAVE_DELAY = 500;

/** Brouillon d'une requête : lecture, puis enregistrement automatique sérialisé. */
export function useDraft(collectionId: string, requestId: string) {
  const { transport, trees } = useApp();
  const tree = trees.get(collectionId);
  const entry = useSignal(tree.entries).find((e) => e.id === requestId);
  const loaded = useSignal(tree.loaded);
  const treeError = useSignal(tree.error);
  const path = entry?.path;
  const [draft, setDraft] = useState<AnyRequestDraft>();
  const [loadError, setLoadError] = useState<CoreError>();
  const [saveState, setSaveState] = useState<SaveState>("saved");
  const [saveError, setSaveError] = useState<CoreError>();

  const store = useRef<{
    path?: string;
    draft?: AnyRequestDraft;
    unsaved?: AnyRequestDraft;
    saving: boolean;
    timer?: ReturnType<typeof setTimeout>;
  }>({ saving: false });

  useEffect(() => {
    const current = store.current;
    current.path = path;
    // Déjà lu : un renommage change le chemin, pas le brouillon en cours.
    if (!path || current.draft) return;
    let live = true;
    transport
      .requestRead(collectionId, path)
      .then((value) => {
        if (!live) return;
        current.draft = value as AnyRequestDraft;
        setDraft(current.draft);
      })
      .catch((error: CoreError) => live && setLoadError(error));
    return () => {
      live = false;
    };
  }, [transport, collectionId, path]);

  /** Écrit la dernière version ; une seule écriture à la fois, la suivante part à la fin. */
  const save = useCallback(async () => {
    const current = store.current;
    clearTimeout(current.timer);
    if (current.saving) return;
    current.saving = true;
    while (current.unsaved && current.path) {
      const value = current.unsaved;
      current.unsaved = undefined;
      setSaveState("saving");
      try {
        await transport.requestSave(collectionId, current.path, value);
        setSaveError(undefined);
        if (!current.unsaved) setSaveState("saved");
      } catch (error) {
        // Rien n'est perdu : la prochaine frappe ou Ctrl+S réessaie.
        current.unsaved ??= value;
        setSaveState("error");
        setSaveError(error as CoreError);
        break;
      }
    }
    current.saving = false;
  }, [transport, collectionId]);

  // Dernière frappe avant de changer d'onglet : écrite sans attendre.
  useEffect(() => () => void save(), [save]);

  const edit = (change: (draft: AnyRequestDraft) => AnyRequestDraft) => {
    const current = store.current;
    if (!current.draft) return;
    current.draft = change(current.draft);
    current.unsaved = current.draft;
    setDraft(current.draft);
    setSaveState("pending");
    clearTimeout(current.timer);
    current.timer = setTimeout(() => void save(), SAVE_DELAY);
  };

  return {
    entry,
    path,
    draft,
    edit,
    save,
    saveState,
    saveError,
    loadError: loadError ?? treeError,
    missing: loaded && !entry,
  };
}

/** Envoi d'une requête : événements réduits en état affiché, annulation. */
export function useSend(collectionId: string) {
  const { transport } = useApp();
  const [response, setResponse] = useState(initialResponse);
  const [execId, setExecId] = useState<number>();
  const [reports, setReports] = useState<readonly ScriptReport[]>([]);
  // Un envoi plus récent rend muets les événements du précédent.
  const current = useRef<{ id?: number; cancelled: boolean }>(undefined);

  const send = (path: string, draft: AnyRequestDraft) => {
    const run: { id?: number; cancelled: boolean } = { cancelled: false };
    current.current = run;
    const live = () => current.current === run;
    setExecId(undefined);
    setReports([]);
    setResponse({ phase: "sending", stages: {} });
    transport
      .requestSend(
        collectionId,
        path,
        draft,
        (event) => live() && setResponse((state) => reduceResponse(state, event)),
        (report) => live() && setReports((list) => [...list, report]),
      )
      .then((id) => {
        run.id = id;
        if (live()) setExecId(id);
        // Annulé avant que l'identifiant soit connu.
        if (run.cancelled) transport.requestCancel(id).catch(() => {});
      })
      .catch((error: CoreError) => live() && setResponse({ phase: "failed", stages: {}, error }));
  };
  const cancel = () => {
    const run = current.current;
    if (!run) return;
    run.cancelled = true;
    if (run.id !== undefined) transport.requestCancel(run.id).catch(() => {});
  };

  return { response, execId, reports, send, cancel };
}
