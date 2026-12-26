import { createSignal, type Accessor } from "../reactive";
import type { CoreError, FileIssue, IndexEntry, NoteHead } from "../bindings";
import type { Transport } from "../transport";

/** Arbre d'une collection ouverte, tenu à jour par le cœur (cache, disque, watcher). */
export interface TreeStore {
  /** Nœuds en ordre d'arbre (parents avant leurs enfants). */
  entries: Accessor<readonly IndexEntry[]>;
  issues: Accessor<readonly FileIssue[]>;
  /** Notes d'équipe : de quoi les compter sans les lire. */
  notes: Accessor<readonly NoteHead[]>;
  loaded: Accessor<boolean>;
  error: Accessor<CoreError | undefined>;
}

/** Arbres des collections ouvertes, un abonnement par collection et par fenêtre. */
export interface Trees {
  /** Arbre de la collection, ouvert au besoin. */
  get(collectionId: string): TreeStore;
  /** Arbre déjà ouvert, sans en ouvrir. */
  peek(collectionId: string): TreeStore | undefined;
}

export function createTrees(transport: Transport): Trees {
  const open = new Map<string, TreeStore>();
  return {
    peek: (id) => open.get(id),
    get(id) {
      const existing = open.get(id);
      if (existing) return existing;
      const [entries, setEntries] = createSignal<readonly IndexEntry[]>([]);
      const [issues, setIssues] = createSignal<readonly FileIssue[]>([]);
      const [notes, setNotes] = createSignal<readonly NoteHead[]>([]);
      const [loaded, setLoaded] = createSignal(false);
      const [error, setError] = createSignal<CoreError>();
      const store = { entries, issues, notes, loaded, error };
      open.set(id, store);
      transport
        .collectionOpen(id, (snapshot) => {
          setEntries(snapshot.entries);
          setIssues(snapshot.issues);
          setNotes(snapshot.notes);
          setLoaded(true);
        })
        .catch((e: CoreError) => {
          setError(e);
          open.delete(id); // nouvelle tentative au prochain accès
        });
      return store;
    },
  };
}

/** Ligne visible de l'arbre. */
export interface Row {
  entry: IndexEntry;
  depth: number;
  hasChildren: boolean;
  /** Position parmi les frères (à partir de 1) et leur nombre, pour l'accessibilité. */
  position: number;
  siblings: number;
}

/** Lignes visibles : un nœud l'est si tous ses ancêtres sont dépliés. */
export function visibleRows(entries: readonly IndexEntry[], expanded: ReadonlySet<string>): Row[] {
  const depth = new Map<string, number>();
  const shown = new Set<string>();
  const counts = new Map<string | null, number>();
  const parents = new Set<string>();
  for (const e of entries) {
    const parent = e.parent ?? null;
    counts.set(parent, (counts.get(parent) ?? 0) + 1);
    if (parent) parents.add(parent);
  }
  const seen = new Map<string | null, number>();
  const rows: Row[] = [];
  for (const e of entries) {
    const parent = e.parent ?? null;
    const position = (seen.get(parent) ?? 0) + 1;
    seen.set(parent, position);
    const d = parent ? (depth.get(parent) ?? 0) + 1 : 0;
    depth.set(e.path, d);
    const visible = parent === null || (shown.has(parent) && expanded.has(parent));
    if (!visible) continue;
    shown.add(e.path);
    rows.push({
      entry: e,
      depth: d,
      hasChildren: parents.has(e.path),
      position,
      siblings: counts.get(parent) ?? 1,
    });
  }
  return rows;
}
