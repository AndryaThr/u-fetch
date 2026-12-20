import { createResource, createSignal } from "solid-js";
import { AppContext } from "./context";
import { createI18n, negotiate } from "./i18n";
import { Shell } from "./shell/Shell";
import { createFonts } from "./theme/fonts";
import type { Transport } from "./transport";
import { loadUiState } from "./uiState";

export function App(props: { transport: Transport }) {
  const i18n = createI18n(negotiate(navigator.languages));
  const [systemFonts, setSystemFonts] = createSignal<readonly string[]>([]);
  const fonts = createFonts(document.documentElement, systemFonts);
  const [info] = createResource(async () => {
    const info = await props.transport.appInfo();
    i18n.setLanguage(negotiate([info.systemLanguage]));
    requestAnimationFrame(() => void props.transport.uiReady());
    return info;
  });
  // Après le premier affichage : la lecture des polices du système ne retarde pas le démarrage.
  requestAnimationFrame(() => {
    props.transport.systemFonts().then(setSystemFonts, () => {});
  });

  return (
    <AppContext.Provider value={{ i18n, transport: props.transport, fonts, systemFonts }}>
      <div class="uf-root" lang={i18n.language()}>
        <Shell info={info()} initial={loadUiState()} />
      </div>
    </AppContext.Provider>
  );
}
