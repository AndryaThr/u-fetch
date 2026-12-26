import { createSignal, type Accessor } from "./reactive";

/** Sections du panneau latéral, dans l'ordre de ses onglets. */
export const SECTIONS = ["info", "notes", "code", "git", "history", "assistant"] as const;
export type Section = (typeof SECTIONS)[number];

/** Champ à montrer dans l'éditeur d'un élément. */
export interface FieldTarget {
  itemId: string;
  /** Chemin du champ : `url`, `headers[X-Trace]`, `body.content`… */
  field: string;
  /** Texte que contient le champ visé, s'il y en a plusieurs au même endroit. */
  text?: string;
}

/** Déplacements demandés par un écran et faits par la coque. */
export interface NavigationHandlers {
  /** Ouvre une requête ou une automatisation dans un onglet, montre un dossier. */
  openItem(collectionId: string, itemId: string): void;
  /** Montre un élément dans le panneau latéral. */
  inspect(collectionId: string, itemId: string): void;
  /** Ouvre une section du panneau latéral pour l'élément courant. */
  showSection(section: Section): void;
}

export interface Navigation extends NavigationHandlers {
  /** La coque se branche ; la fonction rendue la débranche. */
  handle(handlers: NavigationHandlers): () => void;
  /** Champ demandé, jusqu'à ce que l'éditeur l'ait montré. */
  field: Accessor<FieldTarget | undefined>;
  /** Ouvre l'élément et mène au champ. */
  goToField(collectionId: string, target: FieldTarget): void;
  fieldShown(): void;
}

export function createNavigation(): Navigation {
  let current: NavigationHandlers | undefined;
  const [field, setField] = createSignal<FieldTarget>();
  return {
    openItem: (...target) => current?.openItem(...target),
    inspect: (...target) => current?.inspect(...target),
    showSection: (section) => current?.showSection(section),
    handle(handlers) {
      current = handlers;
      return () => {
        if (current === handlers) current = undefined;
      };
    },
    field,
    goToField(collectionId, target) {
      setField(target);
      current?.openItem(collectionId, target.itemId);
    },
    fieldShown: () => setField(undefined),
  };
}
