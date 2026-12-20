import { createEffect, type Accessor } from "solid-js";
import { createStore } from "solid-js/store";

/** Zones de l'interface, chacune avec sa police (plan 07). */
export const ZONES = ["ui", "editor", "output", "console"] as const;
export type Zone = (typeof ZONES)[number];

export interface ZoneFont {
  family: string;
  /** Pixels. */
  size: number;
  line: number;
  weight: number;
  ligatures: boolean;
}

export const DEFAULT_FONTS: Record<Zone, ZoneFont> = {
  ui: { family: "Inter", size: 13, line: 1.4, weight: 400, ligatures: true },
  editor: { family: "JetBrains Mono", size: 13, line: 1.5, weight: 400, ligatures: true },
  output: { family: "IBM Plex Mono", size: 13, line: 1.5, weight: 400, ligatures: false },
  console: { family: "Cascadia Code", size: 12, line: 1.4, weight: 400, ligatures: false },
};

/** Polices livrées avec l'application (theme/fonts.css). */
export const EMBEDDED_FONTS = {
  sans: ["Inter", "IBM Plex Sans", "Geist", "Noto Sans"],
  mono: [
    "JetBrains Mono",
    "IBM Plex Mono",
    "Cascadia Code",
    "Fira Code",
    "Geist Mono",
    "Source Code Pro",
  ],
} as const;

export const MIN_SIZE = 8;
export const MAX_SIZE = 32;
export const MIN_LINE = 1;
export const MAX_LINE = 2.5;

const GENERIC: Record<Zone, string> = {
  ui: "system-ui, sans-serif",
  editor: "ui-monospace, monospace",
  output: "ui-monospace, monospace",
  console: "ui-monospace, monospace",
};

export interface Fonts {
  get(zone: Zone): ZoneFont;
  set(zone: Zone, patch: Partial<ZoneFont>): void;
  /** Change la taille d'un cran (`delta` = ±1), dans [MIN_SIZE, MAX_SIZE]. */
  zoom(zone: Zone, delta: number): void;
  reset(zone: Zone): void;
  /** Vrai si la famille choisie n'est ni embarquée ni installée : la zone retombe sur son défaut. */
  missing(zone: Zone): boolean;
}

const embedded: readonly string[] = [...EMBEDDED_FONTS.sans, ...EMBEDDED_FONTS.mono];

/**
 * Store en mémoire des polices par zone (persistance au plan 09). Chaque
 * changement réécrit les variables CSS `--uf-font-<zone>-*` de `root` : effet
 * immédiat. `systemFonts` : familles installées, connues après coup.
 */
export function createFonts(root: HTMLElement, systemFonts: Accessor<readonly string[]>): Fonts {
  const [state, setState] = createStore<Record<Zone, ZoneFont>>(structuredClone(DEFAULT_FONTS));

  const missing = (zone: Zone) => {
    const family = state[zone].family;
    return !embedded.includes(family) && !systemFonts().includes(family);
  };

  createEffect(() => {
    for (const zone of ZONES) {
      const font = state[zone];
      const fallback = DEFAULT_FONTS[zone].family;
      // La pile CSS fait le repli : famille choisie, défaut de la zone, générique.
      const family = missing(zone) ? fallback : font.family;
      const stack = [family, fallback].filter((f, i, all) => all.indexOf(f) === i);
      const style = root.style;
      style.setProperty(
        `--uf-font-${zone}-family`,
        `${stack.map((f) => JSON.stringify(f)).join(", ")}, ${GENERIC[zone]}`,
      );
      style.setProperty(`--uf-font-${zone}-size`, `${font.size}px`);
      style.setProperty(`--uf-font-${zone}-line`, String(font.line));
      style.setProperty(`--uf-font-${zone}-weight`, String(font.weight));
      style.setProperty(`--uf-font-${zone}-ligatures`, font.ligatures ? "normal" : "none");
    }
  });

  const clamp = (size: number) => Math.min(MAX_SIZE, Math.max(MIN_SIZE, Math.round(size)));
  const clampLine = (line: number) => Math.min(MAX_LINE, Math.max(MIN_LINE, line));

  return {
    get: (zone) => state[zone],
    set: (zone, patch) => {
      const next = { ...patch };
      if (next.size !== undefined) next.size = clamp(next.size);
      if (next.line !== undefined) next.line = clampLine(next.line);
      setState(zone, next);
    },
    zoom: (zone, delta) => setState(zone, "size", (size) => clamp(size + delta)),
    reset: (zone) => setState(zone, structuredClone(DEFAULT_FONTS[zone])),
    missing,
  };
}

/** Zone de l'élément (attribut `data-zone` le plus proche), `ui` par défaut. */
export function zoneOf(element: Element | null): Zone {
  const zone = element?.closest("[data-zone]")?.getAttribute("data-zone");
  return (ZONES as readonly string[]).includes(zone ?? "") ? (zone as Zone) : "ui";
}
