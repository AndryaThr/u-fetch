import { useState } from "react";

/** Valeurs égales, quel que soit l'ordre des clés. */
export function same(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== "object" || typeof b !== "object" || !a || !b) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const left = Object.entries(a).filter(([, v]) => v !== undefined);
  const right = new Map(Object.entries(b).filter(([, v]) => v !== undefined));
  return (
    left.length === right.size &&
    left.every(([key, v]) => right.has(key) && same(v, right.get(key)))
  );
}

/**
 * Brouillon local d'une valeur dont l'écriture normalise la saisie (lignes sans
 * nom, nombres incomplets) : il n'est remplacé que si `value` change ailleurs.
 */
export function useLocal<L, V>(value: V, toLocal: (value: V) => L, toValue: (local: L) => V) {
  const [local, setLocal] = useState(() => toLocal(value));
  const [seen, setSeen] = useState(value);
  if (value !== seen) {
    setSeen(value);
    if (!same(toValue(local) ?? null, value ?? null)) setLocal(toLocal(value));
  }
  return [local, setLocal] as const;
}
