import type { CoreError, Theme, ThemeInfo } from "../bindings";
import { createSignal, type Accessor } from "../reactive";
import type { Transport } from "../transport";
import { resolveScheme, schemeOfFile, SCHEMES, type Mode, type Scheme } from "./apply";

/** Schéma aplati pour `applyScheme` : couleurs, syntaxe, formes et libellés. */
export function schemeOf(theme: Theme): Scheme {
  const scheme: Scheme = { ...theme.colors };
  for (const [key, value] of Object.entries(theme.syntax ?? {})) scheme[`syntax.${key}`] = value;
  for (const [key, value] of Object.entries(theme.shapes ?? {})) scheme[`@shape.${key}`] = value;
  for (const [key, value] of Object.entries(theme.labels ?? {})) scheme[`@label.${key}`] = value;
  return scheme;
}

/** Un schéma et ses fichiers, un par mode. */
export interface SchemeGroup {
  id: string;
  name: string;
  source: ThemeInfo["source"];
  files: Partial<Record<Mode, string>>;
}

/** Regroupe les fichiers par schéma, dans l'ordre de la liste. */
export function schemeGroups(list: readonly ThemeInfo[]): SchemeGroup[] {
  const groups = new Map<string, SchemeGroup>();
  for (const info of list) {
    const { scheme, mode = info.dark ? "dark" : "light" } = schemeOfFile(info.id);
    const group = groups.get(scheme) ?? {
      id: scheme,
      name: info.name.replace(/ (light|dark)$/i, ""),
      source: info.source,
      files: {},
    };
    group.files[mode] = info.id;
    groups.set(scheme, group);
  }
  return [...groups.values()];
}

/** Couleurs d'un fichier de schéma, sans appel au cœur. */
export const colorsOf = (id: string | undefined, custom: Record<string, Scheme>) =>
  id === undefined
    ? undefined
    : (custom[id] ?? (SCHEMES.includes(id) ? resolveScheme(id) : undefined));

export interface Themes {
  /** Schémas intégrés et personnalisés, sans leurs couleurs. */
  list: Accessor<ThemeInfo[]>;
  /** Schémas personnalisés résolus (identifiant → jetons) pour `createTheme`. */
  custom: Accessor<Record<string, Scheme>>;
  error: Accessor<CoreError | undefined>;
  refresh(): Promise<void>;
  get(id: string): Promise<Theme>;
  save(id: string, theme: Theme): Promise<ThemeInfo>;
  remove(id: string): Promise<void>;
  importVscode(json: string): Promise<Theme>;
  exportYaml(id: string): Promise<string>;
}

/**
 * Schémas de couleurs côté UI (plan 10) : liste du cœur, schémas
 * personnalisés relus à chaque `themes_changed` (fichier modifié à la main).
 */
export function createThemes(transport: Transport): Themes {
  const [list, setList] = createSignal<ThemeInfo[]>([]);
  const [custom, setCustom] = createSignal<Record<string, Scheme>>({});
  const [error, setError] = createSignal<CoreError>();

  const loadCustom = async (infos: ThemeInfo[]) => {
    const next: Record<string, Scheme> = {};
    for (const info of infos) {
      if (info.source !== "user") continue;
      try {
        next[info.id] = schemeOf(await transport.themeGet(info.id));
      } catch (e) {
        setError(e as CoreError);
      }
    }
    setCustom(next);
  };

  const refresh = async () => {
    try {
      const infos = await transport.themesList();
      setList(infos);
      await loadCustom(infos);
      setError(undefined);
    } catch (e) {
      setError(e as CoreError);
    }
  };
  void refresh();
  void transport.onThemesChanged((infos) => {
    setList(infos);
    void loadCustom(infos);
  });

  const guard = async <T>(run: () => Promise<T>): Promise<T> => {
    try {
      const value = await run();
      setError(undefined);
      return value;
    } catch (e) {
      setError(e as CoreError);
      throw e;
    }
  };

  return {
    list,
    custom,
    error,
    refresh,
    get: (id) => guard(() => transport.themeGet(id)),
    save: (id, theme) =>
      guard(async () => {
        const info = await transport.themeSave(id, theme);
        await refresh();
        return info;
      }),
    remove: (id) =>
      guard(async () => {
        await transport.themeDelete(id);
        await refresh();
      }),
    importVscode: (json) => guard(() => transport.themeImportVscode(json)),
    exportYaml: (id) => guard(() => transport.themeExport(id)),
  };
}
