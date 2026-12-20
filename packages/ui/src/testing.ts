import axe from "axe-core";
import type { Match } from "./bindings";
import type { Transport } from "./transport";

/** Transport factice pour les tests : recherche par sous-chaîne, sans cœur. */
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
