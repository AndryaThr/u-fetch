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

/** Environnements par collection, partagés par la requête et l'éditeur de variables. */
export function createEnvironments(transport: Transport) {
  const known = new Map<string, Environments>();
  return {
    get(collectionId: string): Environments {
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
