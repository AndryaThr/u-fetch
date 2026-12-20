import { render } from "solid-js/web";
import { App } from "./App";
import type { Transport } from "./transport";

export type { AppInfo, CoreError, Effective, Layer, Match } from "./bindings";
export { createI18n, negotiate, LANGUAGES, type I18n, type Language } from "./i18n";
export type { Transport } from "./transport";
export { App };

/** Monte l'interface dans `root`, branchée sur le transport de l'hôte. */
export function mount(root: HTMLElement, transport: Transport): () => void {
  return render(() => <App transport={transport} />, root);
}
