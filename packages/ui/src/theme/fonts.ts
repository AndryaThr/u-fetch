import { watch, type Accessor } from "../reactive";

/** Zones de l'interface, chacune avec sa police (plan 07). */
export const ZONES = ["ui", "editor", "output", "console"] as const;
export type Zone = (typeof ZONES)[number];

/** Police d'une zone : même forme que `fonts.<zone>` dans settings.yaml (plan 09). */
export interface ZoneFont {
  family: string;
  /** Pixels. */
  size: number;
  lineHeight: number;
  weight: number;
  ligatures: boolean;
}

/** Défauts (identiques à `uf_model::settings::builtin`), en attendant les paramètres. */
export const DEFAULT_FONTS: Record<Zone, ZoneFont> = {
  ui: { family: "Inter", size: 13, lineHeight: 1.4, weight: 400, ligatures: true },
  editor: { family: "JetBrains Mono", size: 13, lineHeight: 1.5, weight: 400, ligatures: true },
  output: { family: "IBM Plex Mono", size: 13, lineHeight: 1.5, weight: 400, ligatures: false },
  console: { family: "Cascadia Code", size: 12, lineHeight: 1.4, weight: 400, ligatures: false },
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

export type FontSettings = Partial<Record<Zone, Partial<ZoneFont>>>;

export interface Fonts {
  get(zone: Zone): ZoneFont;
  set(zone: Zone, patch: Partial<ZoneFont>): void;
  /** Change la taille d'un cran (`delta` = ±1), dans [MIN_SIZE, MAX_SIZE]. */
  zoom(zone: Zone, delta: number): void;
  /** Revient à la police héritée de la zone. */
  reset(zone: Zone): void;
  /** Vrai si la famille choisie n'est ni embarquée ni installée : la zone retombe sur son défaut. */
  missing(zone: Zone): boolean;
  /** Arrête l'écriture des variables CSS (démontage de la fenêtre). */
  dispose(): void;
}

const embedded: readonly string[] = [...EMBEDDED_FONTS.sans, ...EMBEDDED_FONTS.mono];

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

/**
 * Polices par zone, lues dans les paramètres (`fonts.*`) et écrites par
 * `write(chemin, valeur)`. Chaque changement réécrit les variables CSS
 * `--uf-font-<zone>-*` de `root` : effet immédiat.
 */
export function createFonts(
  root: HTMLElement,
  settings: Accessor<FontSettings | undefined>,
  systemFonts: Accessor<readonly string[]>,
  storage: { write(path: string, value: unknown): void; reset(path: string): void },
): Fonts {
  const get = (zone: Zone): ZoneFont => ({ ...DEFAULT_FONTS[zone], ...settings()?.[zone] });

  const missing = (zone: Zone) => {
    const family = get(zone).family;
    return !embedded.includes(family) && !systemFonts().includes(family);
  };

  const stop = watch([settings, systemFonts], () => {
    for (const zone of ZONES) {
      const font = get(zone);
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
      style.setProperty(`--uf-font-${zone}-line`, String(font.lineHeight));
      style.setProperty(`--uf-font-${zone}-weight`, String(font.weight));
      style.setProperty(`--uf-font-${zone}-ligatures`, font.ligatures ? "normal" : "none");
    }
  });

  const set = (zone: Zone, patch: Partial<ZoneFont>) => {
    for (const [key, raw] of Object.entries(patch) as [keyof ZoneFont, unknown][]) {
      let value = raw;
      if (key === "size") value = clamp(Math.round(raw as number), MIN_SIZE, MAX_SIZE);
      if (key === "lineHeight") value = clamp(raw as number, MIN_LINE, MAX_LINE);
      storage.write(`fonts.${zone}.${key}`, value);
    }
  };

  return {
    get,
    set,
    zoom: (zone, delta) => set(zone, { size: get(zone).size + delta }),
    reset: (zone) => storage.reset(`fonts.${zone}`),
    missing,
    dispose: stop,
  };
}

/** Zone de l'élément (attribut `data-zone` le plus proche), `ui` par défaut. */
export function zoneOf(element: Element | null): Zone {
  const zone = element?.closest("[data-zone]")?.getAttribute("data-zone");
  return (ZONES as readonly string[]).includes(zone ?? "") ? (zone as Zone) : "ui";
}
