import type { Tab, TabsState } from "./shell/tabs";

/** État de la coque conservé d'une session à l'autre. */
export interface UiState {
  tabs: TabsState;
  sidebar: { visible: boolean; width: number };
}

export const DEFAULT_UI_STATE: UiState = {
  tabs: { tabs: [{ key: "start-1", kind: "start", pinned: false, preview: false }] },
  sidebar: { visible: true, width: 260 },
};

/** Clé de l'état de la coque dans la table `ui_state` de la base globale (plan 11). */
export const UI_STATE_KEY = "shell";
const KINDS: readonly string[] = ["start", "settings", "collection", "search"];

/** État enregistré (`null` : rien), valeur par défaut pour tout champ absent ou invalide. */
export function parseUiState(text: string | null): UiState {
  let raw: Record<string, unknown> = {};
  try {
    const value: unknown = JSON.parse(text ?? "{}");
    if (value && typeof value === "object") raw = value as Record<string, unknown>;
  } catch {
    // Illisible : défauts.
  }
  const state = structuredClone(DEFAULT_UI_STATE);
  const tabs = raw.tabs as Partial<TabsState> | undefined;
  if (Array.isArray(tabs?.tabs)) {
    state.tabs = {
      tabs: tabs.tabs
        .filter(
          (t: Partial<Tab>): t is Tab =>
            typeof t?.key === "string" &&
            KINDS.includes(t.kind ?? "") &&
            typeof t.pinned === "boolean" &&
            typeof t.preview === "boolean" &&
            (t.title === undefined || typeof t.title === "string"),
        )
        .map(({ key, kind, pinned, preview, title }) =>
          title === undefined
            ? { key, kind, pinned, preview }
            : { key, kind, pinned, preview, title },
        ),
      active: typeof tabs.active === "string" ? tabs.active : undefined,
    };
  }
  const sidebar = raw.sidebar as Partial<UiState["sidebar"]> | undefined;
  if (typeof sidebar?.visible === "boolean") state.sidebar.visible = sidebar.visible;
  if (typeof sidebar?.width === "number" && Number.isFinite(sidebar.width)) {
    state.sidebar.width = sidebar.width;
  }
  return state;
}
