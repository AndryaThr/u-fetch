import type { CookieDraft } from "../bindings";

export type CookieDraftPatch = Partial<CookieDraft>;

export function applyCookiePatch(old: CookieDraft, change: CookieDraftPatch): CookieDraft {
  return { ...old, ...change };
}
