import { useEffect } from "react";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import type { AnyRequestDraft } from "./model";

export type { SaveState } from "./drafts";

/** Brouillon d'une requête. */
export const useDraft = (collectionId: string, requestId: string) =>
  useItemDraft<AnyRequestDraft>(collectionId, requestId);

/** Brouillon d'un fichier de la collection, partagé par tous ceux qui le montrent. */
export function useItemDraft<T extends object>(collectionId: string, itemId: string) {
  const { trees, drafts } = useApp();
  const tree = trees.get(collectionId);
  const entry = useSignal(tree.entries).find((e) => e.id === itemId);
  const loaded = useSignal(tree.loaded);
  const treeError = useSignal(tree.error);
  const item = drafts.get<T>(collectionId, itemId);
  const { draft, saveState, saveError, loadError } = useSignal(item.state);
  useEffect(() => item.hold(), [item]);
  return {
    entry,
    path: entry?.path,
    draft,
    edit: item.edit,
    save: item.save,
    saveState,
    saveError,
    loadError: loadError ?? treeError,
    missing: loaded && !entry,
  };
}
