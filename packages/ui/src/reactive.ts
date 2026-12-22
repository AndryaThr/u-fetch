import { useSyncExternalStore } from "react";

/**
 * Réactivité des stores de l'interface (plan 77, §8.3).
 *
 * Les stores gardent la logique écrite pour Solid : seule l'API réactive
 * change. Un `Accessor` reste une fonction de lecture, mais il porte en plus
 * `subscribe` ; les composants s'y branchent par `useSignal`, qui passe par
 * `useSyncExternalStore`. Il n'y a **pas** de suivi automatique des
 * dépendances : `watch` et `derive` prennent leurs sources explicitement.
 */
export interface Accessor<T> {
  (): T;
  /** S'abonne aux changements ; renvoie le désabonnement. */
  subscribe(listener: () => void): () => void;
}

export type Setter<T> = (next: T | ((previous: T) => T)) => void;

export function createSignal<T>(): [Accessor<T | undefined>, Setter<T | undefined>];
export function createSignal<T>(initial: T): [Accessor<T>, Setter<T>];

/** Valeur observable. Écrire une valeur identique (`Object.is`) ne notifie pas. */
export function createSignal<T>(initial?: T): [Accessor<T | undefined>, Setter<T | undefined>] {
  let value = initial;
  const listeners = new Set<() => void>();

  const read = (() => value) as Accessor<T | undefined>;
  read.subscribe = (listener) => {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  };

  const write: Setter<T | undefined> = (next) => {
    const resolved =
      typeof next === "function"
        ? (next as (previous: T | undefined) => T | undefined)(value)
        : next;
    if (Object.is(resolved, value)) return;
    value = resolved;
    // L'itération d'un Set tient compte des désabonnements faits pendant la diffusion.
    for (const listener of listeners) listener();
  };

  return [read, write];
}

/**
 * Valeur calculée depuis d'autres accesseurs, recalculée seulement après un
 * changement d'une source. Le cache est nécessaire : `useSyncExternalStore`
 * exige qu'une lecture sans changement rende la même référence.
 */
export function derive<T>(sources: readonly Accessor<unknown>[], compute: () => T): Accessor<T> {
  let cached: T;
  let valid = false;
  const listeners = new Set<() => void>();

  // Abonnement pour la durée de vie des sources : un dérivé non observé doit
  // rester juste, sinon sa première lecture après un changement est périmée.
  for (const source of sources) {
    source.subscribe(() => {
      valid = false;
      for (const listener of listeners) listener();
    });
  }

  const read = (() => {
    if (!valid) {
      cached = compute();
      valid = true;
    }
    return cached;
  }) as Accessor<T>;
  read.subscribe = (listener) => {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  };
  return read;
}

/**
 * Exécute `run` tout de suite, puis à chaque changement d'une source.
 * Renvoie l'arrêt de l'observation.
 */
export function watch(sources: readonly Accessor<unknown>[], run: () => void): () => void {
  run();
  const offs = sources.map((source) => source.subscribe(run));
  return () => {
    for (const off of offs) off();
  };
}

/** Lit un accesseur dans un composant React et le réaffiche à chaque changement. */
export function useSignal<T>(source: Accessor<T>): T {
  return useSyncExternalStore(source.subscribe, source, source);
}
