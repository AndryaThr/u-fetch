import { SECTIONS, type Section } from "./navigation";
import { createSignal, type Accessor } from "./reactive";
import type { Tab, TabsState } from "./shell/tabs";

/** Orientation du volet réponse : `vertical` côte à côte, `horizontal` l'un sous l'autre. */
export interface RequestSplit {
  orientation: "vertical" | "horizontal";
  size: number;
}

/** État de la coque conservé d'une session à l'autre. */
export interface UiState {
  tabs: TabsState;
  /** Libellés des icônes du rail affichés. */
  rail: boolean;
  sidebar: { visible: boolean; width: number };
  requestSplit: RequestSplit;
  /** Panneau latéral droit. */
  panel: { visible: boolean; width: number; section: Section };
}

export const DEFAULT_UI_STATE: UiState = {
  tabs: { tabs: [{ key: "start-1", kind: "start", pinned: false, preview: false }] },
  rail: false,
  sidebar: { visible: true, width: 260 },
  requestSplit: { orientation: "horizontal", size: 340 },
  panel: { visible: false, width: 340, section: "info" },
};

/** Clé de l'état de la coque dans la table `ui_state` de la base globale (plan 11). */
export const UI_STATE_KEY = "shell";
const KINDS: readonly string[] = [
  "start",
  "settings",
  "collection",
  "search",
  "request",
  "automation",
];
const SPLIT_MIN = 160;
const SPLIT_MAX = 1400;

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
  if (typeof raw.rail === "boolean") state.rail = raw.rail;
  const sidebar = raw.sidebar as Partial<UiState["sidebar"]> | undefined;
  if (typeof sidebar?.visible === "boolean") state.sidebar.visible = sidebar.visible;
  if (typeof sidebar?.width === "number" && Number.isFinite(sidebar.width)) {
    state.sidebar.width = sidebar.width;
  }
  const split = raw.requestSplit as Partial<RequestSplit> | undefined;
  if (split?.orientation === "horizontal" || split?.orientation === "vertical") {
    state.requestSplit.orientation = split.orientation;
  }
  if (
    typeof split?.size === "number" &&
    Number.isFinite(split.size) &&
    split.size >= SPLIT_MIN &&
    split.size <= SPLIT_MAX
  ) {
    state.requestSplit.size = split.size;
  }
  const panel = raw.panel as Partial<UiState["panel"]> | undefined;
  if (typeof panel?.visible === "boolean") state.panel.visible = panel.visible;
  if (typeof panel?.width === "number" && Number.isFinite(panel.width)) {
    state.panel.width = panel.width;
  }
  const section = SECTIONS.find((name) => name === panel?.section);
  if (section) state.panel.section = section;
  return state;
}

/** Clé de ce que le panneau latéral retient. */
export const PANEL_KEY = "panel";

/** Petits choix gardés d'une session à l'autre : brouillon de note, réponse épinglée… */
export interface Kept {
  values: Accessor<Readonly<Record<string, unknown>>>;
  /** `undefined` oublie la valeur. */
  set(id: string, value: unknown): void;
  /** Relit les valeurs enregistrées. */
  load(text: string | null): void;
}

export function createKept(save: (text: string) => void): Kept {
  const [values, setValues] = createSignal<Readonly<Record<string, unknown>>>({});
  let timer: ReturnType<typeof setTimeout> | undefined;
  return {
    values,
    set(id, value) {
      const { [id]: _, ...rest } = values();
      setValues(value === undefined ? rest : { ...rest, [id]: value });
      // Un brouillon change à chaque frappe.
      clearTimeout(timer);
      timer = setTimeout(() => save(JSON.stringify(values())), 200);
    },
    load(text) {
      try {
        const value: unknown = JSON.parse(text ?? "{}");
        if (value && typeof value === "object") setValues(value as Record<string, unknown>);
      } catch {
        // Illisible : rien de retenu.
      }
    },
  };
}

/** Clé des tailles des zones redimensionnables. */
export const PANES_KEY = "panes";

/** Tailles des zones redimensionnables, en pixels, gardées d'une session à l'autre. */
export interface Panes {
  get(id: string): number | undefined;
  set(id: string, size: number): void;
  /** Relit les tailles enregistrées. */
  load(text: string | null): void;
}

export function createPanes(save: (text: string) => void): Panes {
  let sizes: Record<string, number> = {};
  return {
    get: (id) => sizes[id],
    set(id, size) {
      // 0 : zone pas encore mesurée.
      if (!size || sizes[id] === size) return;
      sizes[id] = size;
      save(JSON.stringify(sizes));
    },
    load(text) {
      try {
        const value: unknown = JSON.parse(text ?? "{}");
        sizes = Object.fromEntries(
          Object.entries(value ?? {}).filter(([, size]) => Number.isFinite(size)),
        ) as Record<string, number>;
      } catch {
        // Illisible : tailles de départ.
      }
    },
  };
}
