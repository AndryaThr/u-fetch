import { createSignal, watch, type Accessor } from "../reactive";

/**
 * Schémas de couleurs (plan 10). Un schéma donne les valeurs des jetons
 * `--uf-color-*` et `--uf-syntax-*` ; il peut en étendre un autre (`extends`).
 * Les schémas intégrés sont des YAML de `theme/schemes/`, au format des
 * schémas personnalisés.
 */
export type Scheme = Record<string, string>;

const sources = import.meta.glob<string>("./schemes/*.yaml", {
  query: "?raw",
  import: "default",
  eager: true,
});

/** Identifiants des schémas intégrés, triés. */
export const SCHEMES = Object.keys(sources)
  .map((path) => path.slice("./schemes/".length, -".yaml".length))
  .sort();

export const DEFAULT_SCHEMES = { light: "u-fetch-light", dark: "u-fetch-dark" } as const;

interface RawScheme {
  name?: string;
  extends?: string;
  colors: Scheme;
}

const SECTIONS = {
  colors: "",
  syntax: "syntax.",
  shapes: "@shape.",
  labels: "@label.",
} as const;

type Section = keyof typeof SECTIONS;

/**
 * Lit le sous-ensemble YAML des schémas : `name`, `extends`, et les tables
 * `colors` / `syntax` / `shapes` / `labels` de chaînes. Les clés de `syntax`
 * sont préfixées `syntax.`, celles des variantes daltonisme `@shape.` et
 * `@label.`.
 */
export function parseScheme(text: string): RawScheme {
  const out: RawScheme = { colors: {} };
  let section: Section | undefined;
  const unquote = (v: string) => v.trim().replace(/^(["'])(.*)\1$/, "$2");
  for (const line of text.split("\n")) {
    if (!line.trim() || line.trimStart().startsWith("#")) continue;
    const indented = /^\s/.test(line);
    const colon = line.indexOf(":");
    if (colon < 0) continue;
    const key = line.slice(0, colon).trim();
    const value = unquote(line.slice(colon + 1));
    if (!indented) {
      section = key in SECTIONS ? (key as Section) : undefined;
      if (key === "name") out.name = value;
      if (key === "extends") out.extends = value;
    } else if (section) {
      out.colors[`${SECTIONS[section]}${key}`] = value;
    }
  }
  return out;
}

/** Couleurs d'un schéma, `extends` résolu ; lève `theme-extends-cycle` sur une boucle. */
export function resolveScheme(
  id: string,
  read: (id: string) => string | undefined = (id) => sources[`./schemes/${id}.yaml`],
  seen: string[] = [],
): Scheme {
  if (seen.includes(id))
    throw { code: "theme-extends-cycle", args: { chain: [...seen, id].join(" → ") } };
  const text = read(id);
  if (text === undefined) throw { code: "theme-not-found", args: { name: id } };
  const raw = parseScheme(text);
  const base = raw.extends ? resolveScheme(raw.extends, read, [...seen, id]) : {};
  return { ...base, ...raw.colors };
}

/** Nom affiché d'un schéma intégré. */
export function schemeName(id: string): string {
  const text = sources[`./schemes/${id}.yaml`];
  return (text && parseScheme(text).name) || id;
}

const HEX = /^#[0-9a-fA-F]{6}$/;

/** Écrit les variables CSS du schéma sur `root` ; `accent` (`#rrggbb`) remplace l'accent. */
export function applyScheme(root: HTMLElement, scheme: Scheme, accent?: string) {
  const colors = { ...scheme };
  if (accent && HEX.test(accent)) {
    colors.accent = colors.focus = colors.mark = accent;
  }
  for (const [key, value] of Object.entries(colors)) {
    // Formes et libellés daltonisme : ce ne sont pas des couleurs CSS.
    if (key.startsWith("@")) continue;
    const name = key.startsWith("syntax.")
      ? `--uf-syntax-${key.slice("syntax.".length)}`
      : `--uf-color-${key.replaceAll(".", "-")}`;
    root.style.setProperty(name, value);
  }
}

export interface ThemeSettings {
  theme?: string;
  colorScheme?: { light?: string; dark?: string };
  accentColor?: string;
}

/** Formes et libellés non colorés d'une variante daltonisme (plan 10). */
export interface ThemeCues {
  shapes: Record<string, string>;
  labels: Record<string, string>;
}

/** Extrait les formes et libellés d'un schéma résolu. */
export function cuesOf(scheme: Scheme): ThemeCues {
  const cues: ThemeCues = { shapes: {}, labels: {} };
  for (const [key, value] of Object.entries(scheme)) {
    if (key.startsWith("@shape.")) cues.shapes[key.slice("@shape.".length)] = value;
    if (key.startsWith("@label.")) cues.labels[key.slice("@label.".length)] = value;
  }
  return cues;
}

const [cues, setCues] = createSignal<ThemeCues>({ shapes: {}, labels: {} });
/** Formes et libellés du schéma appliqué (vide pour les autres schémas). */
export const themeCues: Accessor<ThemeCues> = cues;

/** Mode sombre du système, suivi en direct ; renvoie aussi l'arrêt du suivi. */
function systemDark(): [Accessor<boolean>, () => void] {
  const query = window.matchMedia?.("(prefers-color-scheme: dark)");
  const [dark, setDark] = createSignal(query?.matches ?? false);
  const listener = (e: MediaQueryListEvent) => setDark(e.matches);
  query?.addEventListener("change", listener);
  return [dark, () => query?.removeEventListener("change", listener)];
}

/**
 * Applique le mode (`system`/`light`/`dark`) et le schéma choisis, sans
 * rechargement. Un schéma inconnu retombe sur le schéma u-fetch du mode.
 * Renvoie l'arrêt de l'observation (démontage de la fenêtre).
 */
export function createTheme(
  root: HTMLElement,
  settings: Accessor<ThemeSettings | undefined>,
  custom?: Accessor<Record<string, Scheme>>,
): () => void {
  const [dark, stopSystem] = systemDark();
  const watched: Accessor<unknown>[] = [settings, dark];
  if (custom) watched.push(custom);
  const stop = watch(watched, () => {
    const s = settings();
    const extra = custom?.() ?? {};
    const mode = s?.theme === "light" || s?.theme === "dark" ? s.theme : dark() ? "dark" : "light";
    const wanted = s?.colorScheme?.[mode] ?? DEFAULT_SCHEMES[mode];
    let scheme: Scheme;
    try {
      scheme =
        wanted in extra
          ? extra[wanted]!
          : SCHEMES.includes(wanted)
            ? resolveScheme(wanted)
            : (() => {
                throw { code: "theme-not-found", args: { name: wanted } };
              })();
    } catch {
      scheme = resolveScheme(DEFAULT_SCHEMES[mode]);
    }
    root.dataset.mode = mode;
    root.style.colorScheme = mode;
    setCues(cuesOf(scheme));
    applyScheme(root, scheme, s?.accentColor);
  });
  return () => {
    stop();
    stopSystem();
  };
}
