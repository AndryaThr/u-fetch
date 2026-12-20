import type {
  Added,
  AppInfo,
  CloneProgress,
  CollectionInfo,
  Effective,
  ImportReport,
  ItemRef,
  Layer,
  Match,
} from "./bindings";

/**
 * Seule interface entre l'UI et le cœur. L'UI n'importe jamais Tauri : chaque
 * hôte (desktop par l'IPC Tauri, puis Worker WASM et agent local pour le web)
 * fournit sa propre implémentation.
 */
export interface Transport {
  appInfo(): Promise<AppInfo>;
  /** Signale que l'interface est affichée et interactive (mesure du démarrage, plan 05). */
  uiReady(): Promise<void>;
  /** Familles de polices installées, uniques et triées. */
  systemFonts(): Promise<string[]>;
  /** Classe `items` selon `query` (recherche floue du cœur), meilleur d'abord. */
  paletteSearch(query: string, items: string[]): Promise<Match[]>;
  /** Ouvre une nouvelle fenêtre, avec une collection si `collection` est donné ; rejette avec une `CoreError`. */
  openWindow(collection: string | null): Promise<null>;
  /** Paramètres effectifs (plan 09). */
  settingsGet(): Promise<Effective>;
  /** JSON Schema des paramètres, source du formulaire. */
  settingsSchema(): Promise<string>;
  settingsSet(scope: Layer, path: string, value: unknown): Promise<Effective>;
  settingsReset(scope: Layer, path: string | null): Promise<Effective>;
  settingsImport(yaml: string): Promise<Effective>;
  settingsExport(scope: Layer): Promise<string>;
  /** Appelle `listener` à chaque modification du fichier de paramètres. */
  onSettingsChanged(listener: (effective: Effective) => void): Promise<void>;

  // Gestionnaire de collections (plan 11). Les erreurs sont des `CoreError`.
  collectionsList(): Promise<CollectionInfo[]>;
  /** Crée `name` dans `parent` (`null` : `general.collections.defaultFolder`). */
  collectionCreate(parent: string | null, name: string): Promise<Added>;
  collectionClone(
    url: string,
    parent: string | null,
    onProgress: (progress: CloneProgress) => void,
  ): Promise<Added>;
  /** Annule le clone ou l'import en cours. */
  collectionCloneCancel(): Promise<void>;
  collectionAdd(path: string): Promise<Added>;
  /** Vrai si supprimer les fichiers perdrait du travail non poussé. */
  collectionUnpushed(id: string): Promise<boolean>;
  collectionRemove(id: string, deleteFiles: boolean): Promise<null>;
  collectionRelocate(id: string, path: string): Promise<CollectionInfo>;
  collectionSet(
    id: string,
    color: string | null,
    tags: string[],
    archived: boolean,
  ): Promise<CollectionInfo>;
  /** Ajoute ou retire un favori ; renvoie le nouvel état. */
  favoriteToggle(item: ItemRef): Promise<boolean>;
  favoritesList(): Promise<ItemRef[]>;
  favoritesReorder(order: ItemRef[]): Promise<ItemRef[]>;
  recentsList(): Promise<ItemRef[]>;
  collectionOpened(item: ItemRef): Promise<null>;
  /** Liste des collections en YAML. */
  collectionsExport(): Promise<string>;
  collectionsImport(
    yaml: string,
    onProgress: (progress: CloneProgress) => void,
  ): Promise<ImportReport>;
  /** État de l'interface enregistré sous `key` (base globale). */
  uiStateGet(key: string): Promise<string | null>;
  uiStateSet(key: string, value: string): Promise<null>;
  /** Dialogue natif de choix de dossier ; `null` si annulé. */
  pickFolder(): Promise<string | null>;
  /** Enregistre `text` dans un fichier choisi par l'utilisateur ; `false` si annulé. */
  saveText(name: string, text: string): Promise<boolean>;
}
