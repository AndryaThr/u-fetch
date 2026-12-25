import { createRoot } from "react-dom/client";
import { App } from "./App";
import { createSignal } from "./reactive";
import { createTheme } from "./theme/apply";
import type { Transport } from "./transport";

export type { AppInfo, CoreError, Effective, Layer, Match } from "./bindings";
export { createTransport, type Core } from "./client";
export { createI18n, negotiate, LANGUAGES, type I18n, type Language } from "./i18n";
export type { Feature } from "./features";
export { siteUrl } from "./site";
export type { Transport } from "./transport";
export { App };

/** Thème par défaut, pour ce que l'hôte montre avant l'interface ; rend de quoi l'arrêter. */
export const defaultTheme = () => createTheme(document.documentElement, createSignal({})[0]);

/** Monte l'interface dans `root`, branchée sur le transport de l'hôte. */
export function mount(root: HTMLElement, transport: Transport): () => void {
  const reactRoot = createRoot(root);
  reactRoot.render(<App transport={transport} />);
  return () => reactRoot.unmount();
}
