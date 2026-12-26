import { createContext, useCallback, useContext, useEffect, useMemo, type ReactNode } from "react";
import type { ResolvedVarView } from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { stateOf, tokensOf, type Refs, type VariableState } from "./lookup";

interface ScopeValue {
  collectionId: string;
  /** Fichier de l'élément ouvert : ses dossiers comptent dans la résolution. */
  path: string;
  /** Automatisation : une variable inconnue ici peut naître pendant l'exécution. */
  runtime: boolean;
}
const Scope = createContext<ScopeValue | undefined>(undefined);

/** Donne aux champs qu'il contient les variables de l'élément ouvert. */
export function VariableScope({
  collectionId,
  itemId,
  runtime = false,
  children,
}: {
  collectionId: string;
  itemId: string;
  runtime?: boolean;
  children: ReactNode;
}) {
  const path = useSignal(useApp().trees.get(collectionId).entries).find(
    (entry) => entry.id === itemId,
  )?.path;
  const value = useMemo(
    () => (path ? { collectionId, path, runtime } : undefined),
    [collectionId, path, runtime],
  );
  return <Scope.Provider value={value}>{children}</Scope.Provider>;
}

export const useVariableScope = () => useContext(Scope);

export interface Described {
  state: VariableState;
  /** Valeur et origine, ou « non définie ». */
  text: string;
}

export interface KnownVariables {
  refs: Refs;
  /** Noms proposés après `{{`. */
  names: readonly string[];
  describe(name: string): Described;
  /** Ouvre l'écran des variables sur celle-ci ; absent si elle ne s'y modifie pas. */
  edit(name: string): (() => void) | undefined;
}

/** Hors d'un élément : le nom seul, sans valeur ni état. */
export const NEUTRAL: KnownVariables = {
  refs: new Map(),
  names: [],
  describe: (name) => ({ state: stateOf(name, undefined), text: "" }),
  edit: () => undefined,
};

/** Variables des jetons de `text`, avec leur valeur, et celles qu'on peut proposer. */
export function useVariables(
  collectionId: string,
  path: string,
  text: string,
  runtime = false,
): KnownVariables {
  const { i18n, language, lookups, environments } = useApp();
  const lookup = lookups.get(collectionId, path);
  const refs = useSignal(lookup.refs);
  const known = useSignal(environments.get(collectionId).state);
  useEffect(() => lookup.want(tokensOf(text).map((token) => token.name)), [lookup, text]);

  const names = useMemo(() => {
    const active = known?.environments.find((env) => env.active)?.variables ?? [];
    const usable = [...active, ...(known?.collection ?? [])].filter((v) => v.enabled);
    return [...new Set([...usable, ...(known?.globals ?? [])].map((v) => v.name))].sort();
  }, [known]);

  const describe = useCallback(
    (name: string): Described => {
      const ref: ResolvedVarView | undefined = refs.get(name);
      const state = stateOf(name, ref);
      if (state === "undefined")
        return runtime
          ? { state: "dynamic", text: i18n.t("variables-runtime", { name }) }
          : { state, text: i18n.t("variables-undefined", { name }) };
      return {
        state,
        text: ref
          ? i18n.t("variables-hover", {
              name,
              value: ref.value ?? "",
              scope: ref.scope ? i18n.t(`variables-scope-${ref.scope}`) : "",
              scopeName: ref.scopeName ?? "",
            })
          : name,
      };
    },
    // `i18n` garde la même identité : c'est la langue qui périme les textes.
    // oxlint-disable-next-line react-hooks/exhaustive-deps
    [i18n, language, refs, runtime],
  );
  const edit = useCallback(
    (name: string) => {
      const ref = refs.get(name);
      const state = stateOf(name, ref);
      if (state === "dynamic" || (runtime && state === "undefined")) return undefined;
      return () =>
        environments.edit({ collectionId, name, scope: ref?.scope, scopeName: ref?.scopeName });
    },
    [environments, collectionId, refs, runtime],
  );
  return { refs, names, describe, edit };
}
