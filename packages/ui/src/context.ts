import { createContext, useContext } from "solid-js";
import type { I18n } from "./i18n";
import type { Settings } from "./settings/settings";
import type { Fonts } from "./theme/fonts";
import type { Transport } from "./transport";

/** Services partagés par tous les écrans, fournis par `App`. */
export interface AppServices {
  i18n: I18n;
  transport: Transport;
  fonts: Fonts;
  settings: Settings;
  /** Familles installées (vide tant que le cœur n'a pas répondu). */
  systemFonts: () => readonly string[];
}

export const AppContext = createContext<AppServices>();

export function useApp(): AppServices {
  const services = useContext(AppContext);
  if (!services) throw new Error("useApp() hors de <AppContext.Provider>");
  return services;
}
