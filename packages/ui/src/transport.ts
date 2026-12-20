import type { AppInfo, Effective, Layer, Match } from "./bindings";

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
  /** Ouvre une nouvelle fenêtre ; rejette avec une `CoreError`. */
  openWindow(): Promise<null>;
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
}
