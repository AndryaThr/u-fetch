import type { Tab, TabsState } from "./shell/tabs";

export type Density = "compact" | "comfortable";

/** État de la coque conservé d'une session à l'autre. */
export interface UiState {
  tabs: TabsState;
  sidebar: { visible: boolean; width: number };
  density: Density;
}

export const DEFAULT_UI_STATE: UiState = {
  tabs: { tabs: [{ key: "start-1", kind: "start", pinned: false, preview: false }] },
  sidebar: { visible: true, width: 260 },
  density: "compact",
};

const KEY = "uf-ui-state";
const KINDS: readonly string[] = ["start", "appearance"];

// Provisoire : `localStorage`, remplacé par la table `ui_state` d'`uf-db` au plan 11.
// Seules ces deux fonctions changeront.

/** État enregistré, valeur par défaut pour tout champ absent ou invalide. */
export function loadUiState(): UiState {
  let raw: Record<string, unknown> = {};
  try {
    const value: unknown = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    if (value && typeof value === "object") raw = value as Record<string, unknown>;
  } catch {
    // Illisible : défauts.
  }
  const state = structuredClone(DEFAULT_UI_STATE);
  const tabs = raw.tabs as Partial<TabsState> | undefined;
  if (Array.isArray(tabs?.tabs)) {
    state.tabs = {
      tabs: tabs.tabs.filter(
        (t: Partial<Tab>): t is Tab =>
          typeof t?.key === "string" &&
          KINDS.includes(t.kind ?? "") &&
          typeof t.pinned === "boolean" &&
          typeof t.preview === "boolean",
      ),
      active: typeof tabs.active === "string" ? tabs.active : undefined,
    };
  }
  const sidebar = raw.sidebar as Partial<UiState["sidebar"]> | undefined;
  if (typeof sidebar?.visible === "boolean") state.sidebar.visible = sidebar.visible;
  if (typeof sidebar?.width === "number" && Number.isFinite(sidebar.width)) {
    state.sidebar.width = sidebar.width;
  }
  if (raw.density === "compact" || raw.density === "comfortable") state.density = raw.density;
  return state;
}

export function persistUiState(state: UiState): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(state));
  } catch {
    // Stockage indisponible : l'état n'est simplement pas conservé.
  }
}
