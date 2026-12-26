import { useCallback, useEffect, useState } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";

/** Valeur retenue d'une session à l'autre par le panneau. */
export function useKept<T>(id: string): [T | undefined, (value: T | undefined) => void] {
  const { kept } = useApp();
  const value = useSignal(kept.values)[id] as T | undefined;
  const set = useCallback((next: T | undefined) => kept.set(id, next), [kept, id]);
  return [value, set];
}

/** Change quand un fichier de la collection a pu changer : arbre relu, retour à la fenêtre. */
export function useRevision(collectionId: string): unknown {
  const entries = useSignal(useApp().trees.get(collectionId).entries);
  const [focused, setFocused] = useState(0);
  useEffect(() => {
    const again = () => setFocused((count) => count + 1);
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, []);
  const [revision, setRevision] = useState({});
  // Une frappe enregistrée relit l'arbre : les demandes rapprochées n'en font qu'une.
  useEffect(() => {
    const timer = setTimeout(() => setRevision({}), 200);
    return () => clearTimeout(timer);
  }, [entries, focused]);
  return revision;
}

/**
 * Réponse du cœur à une question. `ask` doit garder son identité tant que la question est
 * la même ; la réponse précédente reste affichée pendant que la suivante arrive.
 */
export function useAnswer<T>(ask: () => Promise<T>): { value?: T; error?: CoreError } {
  const [answer, setAnswer] = useState<{ value?: T; error?: CoreError }>({});
  useEffect(() => {
    let live = true;
    ask().then(
      (value) => live && setAnswer({ value }),
      (error: CoreError) => live && setAnswer((last) => ({ ...last, error })),
    );
    return () => {
      live = false;
    };
  }, [ask]);
  return answer;
}

/** `value`, une fois qu'elle ne change plus depuis `ms`. */
export function useSettled<T>(value: T, ms: number): T {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(value), ms);
    return () => clearTimeout(timer);
  }, [value, ms]);
  return settled;
}
