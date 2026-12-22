import { useCallback, useEffect, useRef, useState } from "react";
import type { CoreError, JsonValue } from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import type { AnyRequestDraft } from "./model";

export type SaveState = "pending" | "saving" | "saved" | "error";

const SAVE_DELAY = 500;

/** Brouillon d'une requête. */
export function useDraft(collectionId: string, requestId: string) {
  const { transport } = useApp();
  return useItemDraft<AnyRequestDraft>(
    collectionId,
    requestId,
    transport.requestRead,
    transport.requestSave,
  );
}

/** Brouillon d'un fichier de la collection : lecture, puis enregistrement automatique sérialisé. */
export function useItemDraft<T extends object>(
  collectionId: string,
  itemId: string,
  read: (collectionId: string, path: string) => Promise<JsonValue>,
  write: (collectionId: string, path: string, draft: JsonValue) => Promise<unknown>,
) {
  const { trees } = useApp();
  const tree = trees.get(collectionId);
  const entry = useSignal(tree.entries).find((e) => e.id === itemId);
  const loaded = useSignal(tree.loaded);
  const treeError = useSignal(tree.error);
  const path = entry?.path;
  const [draft, setDraft] = useState<T>();
  const [loadError, setLoadError] = useState<CoreError>();
  const [saveState, setSaveState] = useState<SaveState>("saved");
  const [saveError, setSaveError] = useState<CoreError>();

  const store = useRef<{
    path?: string;
    draft?: T;
    unsaved?: T;
    saving: boolean;
    timer?: ReturnType<typeof setTimeout>;
  }>({ saving: false });

  useEffect(() => {
    const current = store.current;
    current.path = path;
    // Déjà lu : un renommage change le chemin, pas le brouillon en cours.
    if (!path || current.draft) return;
    let live = true;
    read(collectionId, path)
      .then((value) => {
        if (!live) return;
        current.draft = value as T;
        setDraft(current.draft);
      })
      .catch((error: CoreError) => live && setLoadError(error));
    return () => {
      live = false;
    };
  }, [read, collectionId, path]);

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
        await write(collectionId, current.path, value as JsonValue);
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
  }, [write, collectionId]);

  // Dernière frappe avant de changer d'onglet : écrite sans attendre.
  useEffect(() => () => void save(), [save]);

  const edit = (change: (draft: T) => T) => {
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
