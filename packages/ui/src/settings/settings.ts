import { createSignal, type Accessor } from "../reactive";
import type { CoreError, Effective, Layer } from "../bindings";
import type { Transport } from "../transport";

/** Type de widget d'un paramètre, déduit du JSON Schema. */
export type FieldKind = "boolean" | "integer" | "number" | "string" | "enum" | "list";

export interface Field {
  /** Chemin dans settings.yaml : `requestDefaults.timeoutMs`. */
  path: string;
  /** Catégorie = clé de premier niveau. */
  category: string;
  kind: FieldKind;
  options?: string[];
}

type Schema = {
  $ref?: string;
  type?: string | string[];
  enum?: string[];
  const?: string;
  oneOf?: Schema[];
  properties?: Record<string, Schema>;
  $defs?: Record<string, Schema>;
};

/** Liste des paramètres, dans l'ordre du schéma (= ordre canonique du fichier). */
export function fields(schemaText: string): Field[] {
  const root = JSON.parse(schemaText) as Schema;
  const resolve = (node: Schema): Schema =>
    node.$ref ? (root.$defs?.[node.$ref.split("/").pop()!] ?? {}) : node;
  // Une valeur commentée dans le code Rust sort en `oneOf` : `const` ou `enum`.
  const options = (node: Schema): string[] =>
    node.enum ?? (node.const ? [node.const] : (node.oneOf ?? []).flatMap(options));
  const out: Field[] = [];
  const walk = (node: Schema, prefix: string) => {
    for (const [key, raw] of Object.entries(resolve(node).properties ?? {})) {
      const child = resolve(raw);
      const path = prefix ? `${prefix}.${key}` : key;
      const category = path.split(".")[0]!;
      if (child.properties) walk(child, path);
      else if (options(child).length > 0)
        out.push({ path, category, kind: "enum", options: options(child) });
      else if (child.type === "array") out.push({ path, category, kind: "list" });
      else if (child.type === "boolean" || child.type === "integer" || child.type === "number")
        out.push({ path, category, kind: child.type });
      else out.push({ path, category, kind: "string" });
    }
  };
  walk(root, "");
  return out;
}

/** Valeur au chemin `a.b.c` d'un objet JSON. */
export function valueAt(value: unknown, path: string): unknown {
  return path
    .split(".")
    .reduce<unknown>(
      (v, key) => (v && typeof v === "object" ? (v as Record<string, unknown>)[key] : undefined),
      value,
    );
}

/** Identifiant Fluent d'un paramètre : `setting-requestDefaults-timeoutMs`. */
export const labelId = (path: string) => `setting-${path.replaceAll(".", "-")}`;

export interface Settings {
  effective: Accessor<Effective | undefined>;
  /** Résolue après la première lecture, réussie ou non. */
  loaded: Promise<void>;
  get<T>(path: string): T | undefined;
  /** Écrit dans la couche utilisateur ; rejette avec une `CoreError`. */
  set(path: string, value: unknown): Promise<void>;
  /** Revient à la valeur héritée (retire la valeur de la couche utilisateur). */
  reset(path: string): Promise<void>;
  origin(path: string): Layer | undefined;
  /** Dernière erreur d'écriture, pour l'affichage. */
  error: Accessor<CoreError | undefined>;
}

/**
 * Paramètres effectifs côté UI : lus au démarrage, mis à jour à chaque
 * écriture et à chaque modification du fichier (autre fenêtre, éditeur externe).
 */
export function createSettings(transport: Transport): Settings {
  const [effective, setEffective] = createSignal<Effective>();
  const [error, setError] = createSignal<CoreError>();
  const loaded = transport.settingsGet().then(setEffective, () => {});
  void transport.onSettingsChanged(setEffective);

  const write = async (run: () => Promise<Effective>) => {
    try {
      setEffective(await run());
      setError(undefined);
    } catch (e) {
      // L'erreur d'une entrée de liste s'affiche sous elle, pas en haut de l'écran.
      if ((e as CoreError).args?.index === undefined) setError(e as CoreError);
      throw e;
    }
  };

  return {
    effective,
    loaded,
    get: <T>(path: string) => valueAt(effective()?.value, path) as T | undefined,
    set: (path, value) => write(() => transport.settingsSet("user", path, value)),
    reset: (path) => write(() => transport.settingsReset("user", path)),
    origin: (path) => effective()?.origin[path],
    error,
  };
}
