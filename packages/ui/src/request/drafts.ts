import type { CoreError, JsonValue } from "../bindings";
import { createSignal, watch, type Accessor } from "../reactive";
import type { Transport } from "../transport";
import type { Trees } from "../tree/store";

export type SaveState = "pending" | "saving" | "saved" | "error";

export interface DraftState<T> {
  draft?: T;
  saveState: SaveState;
  saveError?: CoreError;
  loadError?: CoreError;
}

/** Fichier ouvert : l'onglet et le panneau latéral modifient le même brouillon. */
export interface ItemDraft<T> {
  state: Accessor<DraftState<T>>;
  /** Modifie le brouillon ; il s'enregistre seul un peu plus tard. */
  edit(change: (draft: T) => T): void;
  /** Écrit la dernière version sans attendre. */
  save(): Promise<void>;
  /** Le fichier a été réécrit ailleurs (version restaurée) : le relit. */
  reload(): void;
  /** Garde le brouillon ouvert ; la fonction rendue l'écrit et le libère. */
  hold(): () => void;
}

const SAVE_DELAY = 500;

/** Brouillons des fichiers ouverts, par élément. */
export function createDrafts(transport: Transport, trees: Trees) {
  const open = new Map<string, ItemDraft<object>>();

  const create = (key: string, collectionId: string, itemId: string): ItemDraft<object> => {
    const { entries } = trees.get(collectionId);
    const [state, setState] = createSignal<DraftState<object>>({ saveState: "saved" });
    const patch = (change: Partial<DraftState<object>>) => setState((s) => ({ ...s, ...change }));
    const entry = () => entries().find((e) => e.id === itemId);
    let unsaved: object | undefined;
    let saving = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let holders = 0;
    let round = 0;

    const load = () => {
      const found = entry();
      if (!found) return;
      const mine = ++round;
      const read = found.kind === "automation" ? transport.automationRead : transport.requestRead;
      read(collectionId, found.path).then(
        (value) => {
          if (mine === round) patch({ draft: value as object, loadError: undefined });
        },
        (loadError: CoreError) => mine === round && patch({ loadError }),
      );
    };
    let asked: string | undefined;
    // Déjà lu : un renommage change le chemin, pas le brouillon en cours.
    const follow = () => {
      const path = entry()?.path;
      if (!path || path === asked || state().draft) return;
      asked = path;
      load();
    };

    /** Une seule écriture à la fois, la suivante part à la fin. */
    const save = async () => {
      clearTimeout(timer);
      if (saving) return;
      saving = true;
      for (let found = entry(); unsaved && found; found = entry()) {
        const value = unsaved;
        unsaved = undefined;
        patch({ saveState: "saving" });
        const write =
          found.kind === "automation" ? transport.automationSave : transport.requestSave;
        try {
          await write(collectionId, found.path, value as JsonValue);
          patch({ saveError: undefined, ...(!unsaved && { saveState: "saved" }) });
        } catch (error) {
          // Rien n'est perdu : la prochaine frappe ou Ctrl+S réessaie.
          unsaved ??= value;
          patch({ saveState: "error", saveError: error as CoreError });
          break;
        }
      }
      saving = false;
    };

    let stop: (() => void) | undefined;
    const item: ItemDraft<object> = {
      state,
      edit(change) {
        const { draft } = state();
        if (!draft) return;
        unsaved = change(draft);
        patch({ draft: unsaved, saveState: "pending" });
        clearTimeout(timer);
        timer = setTimeout(() => void save(), SAVE_DELAY);
      },
      save,
      reload() {
        clearTimeout(timer);
        unsaved = undefined;
        patch({ saveState: "saved", saveError: undefined });
        load();
      },
      hold() {
        open.set(key, item);
        if (!holders++) stop = watch([entries], follow);
        return () => {
          if (--holders) return;
          stop?.();
          // Dernière frappe avant de changer d'onglet : écrite avant d'oublier le brouillon.
          void save().then(() => {
            if (!holders && open.get(key) === item && !unsaved) open.delete(key);
          });
        };
      },
    };
    return item;
  };

  const keyOf = (collectionId: string, itemId: string) => `${collectionId}:${itemId}`;
  return {
    get<T extends object>(collectionId: string, itemId: string): ItemDraft<T> {
      const key = keyOf(collectionId, itemId);
      let item = open.get(key);
      if (!item) open.set(key, (item = create(key, collectionId, itemId)));
      return item as unknown as ItemDraft<T>;
    },
    /** Relit un fichier réécrit ailleurs, s'il est ouvert. */
    reload: (collectionId: string, itemId: string) =>
      open.get(keyOf(collectionId, itemId))?.reload(),
  };
}

export type Drafts = ReturnType<typeof createDrafts>;
