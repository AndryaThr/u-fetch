import { createSignal, type Accessor } from "../reactive";
import type { CollectionInfo, CoreError, ItemRef } from "../bindings";
import type { Transport } from "../transport";

/** Référence d'une collection entière dans les favoris et récents. */
export const collectionRef = (id: string): ItemRef => ({
  kind: "collection",
  collectionId: id,
  itemId: "",
});

export const sameItem = (a: ItemRef, b: ItemRef) =>
  a.kind === b.kind && a.collectionId === b.collectionId && (a.itemId ?? "") === (b.itemId ?? "");

/** Liste des collections, favoris et récents, relus après chaque modification. */
export interface CollectionsStore {
  list: Accessor<readonly CollectionInfo[]>;
  favorites: Accessor<readonly ItemRef[]>;
  recents: Accessor<readonly ItemRef[]>;
  /** Dernière erreur de lecture. */
  error: Accessor<CoreError | undefined>;
  refresh(): Promise<void>;
  byId(id: string): CollectionInfo | undefined;
  /** Collections favorites, dans l'ordre de l'utilisateur (raccourcis `Ctrl+1…9`). */
  favoriteCollections(): CollectionInfo[];
  toggleFavorite(item: ItemRef): Promise<void>;
  /** Place un favori à l'index `to` (clavier ou glisser-déposer). */
  moveFavorite(item: ItemRef, to: number): Promise<void>;
  /** Note l'ouverture (récents, date de dernière ouverture). */
  opened(item: ItemRef): Promise<void>;
}

export function createCollections(transport: Transport): CollectionsStore {
  const [list, setList] = createSignal<readonly CollectionInfo[]>([]);
  const [favorites, setFavorites] = createSignal<readonly ItemRef[]>([]);
  const [recents, setRecents] = createSignal<readonly ItemRef[]>([]);
  const [error, setError] = createSignal<CoreError>();

  const refresh = async () => {
    try {
      const [l, f, r] = await Promise.all([
        transport.collectionsList(),
        transport.favoritesList(),
        transport.recentsList(),
      ]);
      setList(l);
      setFavorites(f);
      setRecents(r);
      setError(undefined);
    } catch (e) {
      setError(e as CoreError);
    }
  };
  void refresh();

  const byId = (id: string) => list().find((c) => c.id === id);

  return {
    list,
    favorites,
    recents,
    error,
    refresh,
    byId,
    favoriteCollections: () =>
      favorites().flatMap((f) => {
        const c = f.kind === "collection" ? byId(f.collectionId) : undefined;
        return c ? [c] : [];
      }),
    async toggleFavorite(item) {
      await transport.favoriteToggle(item);
      await refresh();
    },
    async moveFavorite(item, to) {
      const rest = favorites().filter((f) => !sameItem(f, item));
      const index = Math.max(0, Math.min(to, rest.length));
      setFavorites(
        await transport.favoritesReorder([...rest.slice(0, index), item, ...rest.slice(index)]),
      );
    },
    async opened(item) {
      await transport.collectionOpened(item);
      await refresh();
    },
  };
}
