import type { EnvironmentsState } from "../bindings";
import { createSignal, type Accessor } from "../reactive";
import type { Transport } from "../transport";

export interface Environments {
  state: Accessor<EnvironmentsState | undefined>;
  /** Relit l'état dans le cœur. */
  load(): Promise<void>;
  /** État renvoyé par le cœur après une modification. */
  set(state: EnvironmentsState): void;
}

/** Variable à montrer dans l'écran des variables. */
export interface VariableTarget {
  collectionId: string;
  name: string;
  /** Portée et nom de portée de sa définition ; absents : elle reste à définir. */
  scope?: string | null;
  scopeName?: string | null;
}

export interface EnvironmentsStore {
  get(collectionId: string): Environments;
  /** Variable dont on demande la modification. */
  editing: Accessor<VariableTarget | undefined>;
  edit(target: VariableTarget | undefined): void;
}

/** Environnements par collection, partagés par la requête et l'éditeur de variables. */
export function createEnvironments(transport: Transport): EnvironmentsStore {
  const known = new Map<string, Environments>();
  const [editing, edit] = createSignal<VariableTarget>();
  return {
    editing,
    edit,
    get(collectionId) {
      let environments = known.get(collectionId);
      if (!environments) {
        const [state, set] = createSignal<EnvironmentsState>();
        environments = {
          state,
          set,
          load: async () => set(await transport.environmentsList(collectionId)),
        };
        known.set(collectionId, environments);
      }
      return environments;
    },
  };
}
