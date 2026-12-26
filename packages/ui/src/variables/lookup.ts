import type { ResolvedVarView } from "../bindings";
import type { EnvironmentsStore } from "../environments/store";
import { createSignal, watch, type Accessor } from "../reactive";
import type { Transport } from "../transport";

export type VariableState = "defined" | "secret" | "dynamic" | "undefined";

/** Jeton `{{nom}}` d'un texte ; positions en unités de la chaîne JavaScript. */
export interface Token {
  name: string;
  start: number;
  end: number;
}

/** Mêmes jetons que `uf_vars::resolver` : ni vides, ni imbriqués, sur une ligne. */
export function tokensOf(text: string): Token[] {
  const out: Token[] = [];
  for (const match of text.matchAll(/\{\{((?:(?!\{\{|\}\})[^\r\n])+)\}\}/g)) {
    const name = match[1]!.trim();
    if (name) out.push({ name, start: match.index, end: match.index + match[0].length });
  }
  return out;
}

/** État d'une variable ; avant la réponse du cœur, elle est tenue pour définie. */
export function stateOf(name: string, ref: ResolvedVarView | undefined): VariableState {
  if (ref && (ref.value === null || ref.value === undefined)) return "undefined";
  if (ref?.secret) return "secret";
  return ref?.scope === "dynamic" || /^(\$|fn:)/.test(name) ? "dynamic" : "defined";
}

export type Refs = ReadonlyMap<string, ResolvedVarView>;

export interface Lookup {
  /** Variables demandées, par nom ; une absente n'a pas encore sa réponse. */
  refs: Accessor<Refs>;
  /** Demande des noms ; les demandes d'un même instant partent ensemble. */
  want(names: readonly string[]): void;
}

/** Au-delà, les éléments les moins récemment ouverts sont oubliés. */
const MAX_ITEMS = 100;

/**
 * Valeur et origine des variables, par élément de collection. Un tableau de deux cents
 * champs ne fait qu'un appel au cœur ; un environnement modifié relance le calcul.
 */
export function createLookups(transport: Transport, environments: EnvironmentsStore) {
  const items = new Map<string, Lookup & { stop(): void }>();
  const create = (collectionId: string, path: string) => {
    const [refs, setRefs] = createSignal<Refs>(new Map());
    const wanted = new Set<string>();
    let timer: ReturnType<typeof setTimeout> | undefined;
    let round = 0;
    const load = () => {
      timer = undefined;
      const mine = ++round;
      const template = [...wanted].map((name) => `{{${name}}}`).join("\n");
      transport.resolvePreview(collectionId, path, template).then(
        (preview) => {
          if (mine === round) setRefs(new Map(preview.refs.map((ref) => [ref.name, ref])));
        },
        () => {},
      );
    };
    const schedule = () => {
      if (wanted.size) timer ??= setTimeout(load, 30);
    };
    let first = true;
    const stopWatch = watch([environments.get(collectionId).state], () => {
      if (!first) schedule();
      first = false;
    });
    return {
      refs,
      want(names: readonly string[]) {
        const before = wanted.size;
        for (const name of names) wanted.add(name);
        if (wanted.size !== before) schedule();
      },
      stop() {
        clearTimeout(timer);
        stopWatch();
      },
    };
  };
  return {
    get(collectionId: string, path: string): Lookup {
      const key = `${collectionId}\n${path}`;
      const found = items.get(key) ?? create(collectionId, path);
      items.delete(key);
      items.set(key, found);
      if (items.size > MAX_ITEMS) {
        const [oldest, lookup] = items.entries().next().value!;
        lookup.stop();
        items.delete(oldest);
      }
      return found;
    },
  };
}
export type Lookups = ReturnType<typeof createLookups>;
