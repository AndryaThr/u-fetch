/** Déplacements demandés par un écran et faits par la coque. */
export interface NavigationHandlers {
  /** Ouvre une requête ou une automatisation dans un onglet, montre un dossier. */
  openItem(collectionId: string, itemId: string): void;
  /** Montre un élément dans le panneau latéral. */
  inspect(collectionId: string, itemId: string): void;
}

export interface Navigation extends NavigationHandlers {
  /** La coque se branche ; la fonction rendue la débranche. */
  handle(handlers: NavigationHandlers): () => void;
}

export function createNavigation(): Navigation {
  let current: NavigationHandlers | undefined;
  return {
    openItem: (...target) => current?.openItem(...target),
    inspect: (...target) => current?.inspect(...target),
    handle(handlers) {
      current = handlers;
      return () => {
        if (current === handlers) current = undefined;
      };
    },
  };
}
