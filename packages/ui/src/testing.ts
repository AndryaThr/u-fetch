import axe from "axe-core";
import schema from "../../../schemas/settings.schema.json?raw";
import type { Effective, Layer, Match } from "./bindings";
import { DEFAULT_FONTS } from "./theme/fonts";
import type { Transport } from "./transport";

type Json = Record<string, unknown>;

/** Défauts réduits pour les tests (le vrai `builtin` vit dans uf-model). */
const DEFAULTS: Json = {
  general: { language: "system", theme: "system", density: "comfortable" },
  fonts: structuredClone(DEFAULT_FONTS),
  requestDefaults: {
    timeoutMs: 30000,
    followRedirects: true,
    httpVersion: "auto",
    proxy: "system",
  },
  shortcuts: [],
};

function leaves(value: unknown, prefix: string, out: string[]) {
  if (value && typeof value === "object" && !Array.isArray(value)) {
    for (const [k, v] of Object.entries(value)) leaves(v, prefix ? `${prefix}.${k}` : k, out);
  } else out.push(prefix);
  return out;
}

function merge(base: Json, top: Json): Json {
  const out: Json = structuredClone(base);
  for (const [k, v] of Object.entries(top)) {
    const b = out[k];
    out[k] =
      v && typeof v === "object" && !Array.isArray(v) && b && typeof b === "object"
        ? merge(b as Json, v as Json)
        : v;
  }
  return out;
}

function setPath(target: Json, path: string, value: unknown) {
  const keys = path.split(".");
  let node = target;
  for (const key of keys.slice(0, -1)) node = (node[key] ??= {}) as Json;
  node[keys.at(-1)!] = value;
}

function removePath(target: Json, path: string) {
  const keys = path.split(".");
  let node: Json | undefined = target;
  for (const key of keys.slice(0, -1)) node = node?.[key] as Json | undefined;
  if (node) delete node[keys.at(-1)!];
}

/** Paramètres en mémoire : couche utilisateur au-dessus de défauts réduits. */
export function fakeSettings() {
  let user: Json = {};
  const listeners: ((e: Effective) => void)[] = [];
  const effective = (): Effective => {
    const origin: Record<string, Layer> = {};
    for (const path of leaves(DEFAULTS, "", [])) origin[path] = "builtin";
    for (const path of leaves(user, "", [])) origin[path] = "user";
    return { value: merge(DEFAULTS, user), origin, warnings: [] };
  };
  return {
    user: () => user,
    /** Simule une modification externe du fichier. */
    replace(next: Json) {
      user = next;
      for (const l of listeners) l(effective());
    },
    transport: {
      settingsGet: async () => effective(),
      settingsSchema: async () => schema,
      settingsSet: async (_scope: Layer, path: string, value: unknown) => {
        if (path === "requestDefaults.timeoutMs" && typeof value !== "number") {
          throw { code: "settings-invalid", args: { path, layer: "user", value: String(value) } };
        }
        setPath(user, path, value);
        return effective();
      },
      settingsReset: async (_scope: Layer, path: string | null) => {
        if (path) removePath(user, path);
        else user = {};
        return effective();
      },
      settingsImport: async () => effective(),
      settingsExport: async () => "",
      onSettingsChanged: async (listener: (e: Effective) => void) => {
        listeners.push(listener);
      },
    } satisfies Partial<Transport>,
  };
}

/** Transport factice pour les tests : recherche par sous-chaîne, paramètres en mémoire. */
export function fakeTransport(overrides: Partial<Transport> = {}): Transport {
  return {
    appInfo: async () => ({ name: "u-fetch", version: "1.2.3", systemLanguage: "en" }),
    uiReady: async () => {},
    systemFonts: async () => ["Arial", "Segoe UI"],
    paletteSearch: async (query, items) =>
      items.flatMap((item, index): Match[] => {
        const at = item.toLowerCase().indexOf(query.toLowerCase());
        if (at < 0) return [];
        const positions = Array.from({ length: query.length }, (_, i) => at + i);
        return [{ index, score: 0, positions }];
      }),
    openWindow: async () => null,
    ...fakeSettings().transport,
    ...overrides,
  };
}

/** Violations `axe-core` du DOM rendu (contraste exclu : jsdom ne calcule pas les styles). */
export async function axeViolations(root: Element): Promise<string[]> {
  const results = await axe.run(root, { rules: { "color-contrast": { enabled: false } } });
  return results.violations.map(
    (v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`,
  );
}
