import { createContext, useContext } from "react";
import type { AutomationRuns } from "./automation/runs";
import type { CollectionsStore } from "./collections/store";
import type { EnvironmentsStore } from "./environments/store";
import type { Features } from "./features";
import type { I18n, Language } from "./i18n";
import type { Agents } from "./settings/agents";
import type { Settings } from "./settings/settings";
import type { Navigation } from "./navigation";
import type { Accessor } from "./reactive";
import type { Drafts } from "./request/drafts";
import type { Runs } from "./request/runs";
import type { Fonts } from "./theme/fonts";
import type { Themes } from "./theme/themes";
import type { Trees } from "./tree/store";
import type { Transport } from "./transport";
import type { Kept, Panes } from "./uiState";
import type { Lookups } from "./variables/lookup";

/** Services partagés par tous les écrans, fournis par `App`. */
export interface AppServices {
  i18n: I18n;
  /** Langue affichée : en changer réaffiche tous les consommateurs du contexte. */
  language: Language;
  transport: Transport;
  fonts: Fonts;
  settings: Settings;
  /** Serveur MCP et demandes d'accord des agents (plan 52). */
  agents: Agents;
  /** Schémas de couleurs intégrés et personnalisés (plan 10). */
  themes: Themes;
  /** Collections connues, favoris et récents (plan 11). */
  collections: CollectionsStore;
  /** Arbres des collections ouvertes (plan 12). */
  trees: Trees;
  /** Fichiers ouverts et modifiés, partagés par l'onglet et le panneau. */
  drafts: Drafts;
  /** Envois et réponses des requêtes ouvertes. */
  runs: Runs;
  /** Exécutions des automatisations (plan 31). */
  automations: AutomationRuns;
  /** Environnements et variables par collection. */
  environments: EnvironmentsStore;
  /** Valeur et origine des variables des champs ouverts. */
  lookups: Lookups;
  /** Ouverture d'un élément depuis n'importe quel écran. */
  navigation: Navigation;
  /** Ce que cet hôte offre ou non (version web). */
  features: Features;
  /** Tailles des zones redimensionnables. */
  panes: Panes;
  /** Ce que le panneau latéral retient (brouillons de notes, réponses épinglées). */
  kept: Kept;
  /** Familles installées (vide tant que le cœur n'a pas répondu). */
  systemFonts: Accessor<readonly string[]>;
}

export const AppContext = createContext<AppServices | undefined>(undefined);

/** Type d'un champ qui porte un secret : caché, sauf si `security.maskSecrets` est désactivé. */
export const useSecretType = () =>
  useApp().settings.get<boolean>("security.maskSecrets") === false ? "text" : "password";

export function useApp(): AppServices {
  const services = useContext(AppContext);
  if (!services) throw new Error("useApp() hors de <AppContext.Provider>");
  return services;
}
