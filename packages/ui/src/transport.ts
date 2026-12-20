import type { AppInfo, Match } from "./bindings";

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
}
