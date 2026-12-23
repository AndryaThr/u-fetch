import type { Scheme } from "./apply";

/**
 * Contraste WCAG des schémas de couleurs (plan 10) — miroir de
 * `xtask/src/contrast.rs` pour l'aperçu en direct de l'éditeur. Toute paire
 * ajoutée au contrôle Rust doit l'être ici aussi : mêmes paires, mêmes seuils.
 */

/** Paires vérifiées : (avant-plan, fond). */
export const TEXT_PAIRS: [string, string][] = [
  ["fg", "bg"],
  ["fg-muted", "bg"],
  ["fg", "bg-subtle"],
  ["fg-muted", "bg-subtle"],
  ["fg", "bg-raised"],
  ["fg-muted", "bg-raised"],
  ["fg", "bg-hover"],
  ["fg", "bg-selected"],
  ["accent", "bg"],
  ["accent", "bg-subtle"],
  ["accent-fg", "accent"],
  ["warning", "bg"],
  ["danger", "bg"],
  ["success", "bg"],
  ["fg", "diff.added-bg"],
  ["fg", "diff.removed-bg"],
];

const TEXT_PREFIXES = [
  "method.",
  "status.",
  "log.",
  "git.",
  "diff.added",
  "diff.removed",
  "syntax.",
];
const GRAPHIC_PREFIXES = ["graph.", "timing.", "focus"];

function channel(value: number): number {
  const c = value / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

/** Luminance relative WCAG d'une couleur `#rrggbb` ; `undefined` si invalide. */
export function luminance(hex: string | undefined): number | undefined {
  if (!hex || !/^#[0-9a-fA-F]{6}$/.test(hex)) return undefined;
  return (
    0.2126 * channel(parseInt(hex.slice(1, 3), 16)) +
    0.7152 * channel(parseInt(hex.slice(3, 5), 16)) +
    0.0722 * channel(parseInt(hex.slice(5, 7), 16))
  );
}

/** Ratio de contraste WCAG entre deux couleurs `#rrggbb`. */
export function contrastRatio(a: string | undefined, b: string | undefined): number | undefined {
  const la = luminance(a);
  const lb = luminance(b);
  if (la === undefined || lb === undefined) return undefined;
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

export interface ContrastIssue {
  foreground: string;
  background: string;
  ratio: number;
  minimum: number;
}

/** Paires sous le seuil pour un schéma résolu (AA 4,5:1, AAA 7:1 pour `high-contrast-*`). */
export function contrastIssues(scheme: Scheme, id = ""): ContrastIssue[] {
  const high = id.startsWith("high-contrast");
  const textMin = high ? 7 : 4.5;
  const issues: ContrastIssue[] = [];
  const check = (foreground: string, background: string, minimum: number) => {
    const ratio = contrastRatio(scheme[foreground], scheme[background]);
    if (ratio !== undefined && ratio + 1e-9 < minimum)
      issues.push({ foreground, background, ratio, minimum });
  };
  for (const [fg, bg] of TEXT_PAIRS) check(fg, bg, textMin);
  for (const key of Object.keys(scheme)) {
    if (key.startsWith("@")) continue;
    if (TEXT_PREFIXES.some((p) => key.startsWith(p)) && !key.endsWith("-bg"))
      check(key, "bg", textMin);
    if (GRAPHIC_PREFIXES.some((p) => key.startsWith(p))) check(key, "bg", 3);
  }
  if (high) check("border", "bg", 3);
  return issues;
}
