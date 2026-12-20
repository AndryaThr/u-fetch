import { createEffect, createResource, createSignal, Show } from "solid-js";
import { createCollections } from "./collections/store";
import { createTrees } from "./tree/store";
import { AppContext } from "./context";
import { createI18n, negotiate } from "./i18n";
import { createSettings } from "./settings/settings";
import { Shell } from "./shell/Shell";
import { createTheme, type ThemeSettings } from "./theme/apply";
import { createFonts, type FontSettings } from "./theme/fonts";
import type { Transport } from "./transport";
import { parseUiState, UI_STATE_KEY } from "./uiState";

export function App(props: { transport: Transport }) {
  const i18n = createI18n(negotiate(navigator.languages));
  const settings = createSettings(props.transport);
  const collections = createCollections(props.transport);
  const trees = createTrees(props.transport);
  // Fenêtre ouverte pour une collection (`?collection=<id>`) : son état n'est pas
  // enregistré, pour ne pas écraser celui de la fenêtre principale.
  const collection = new URLSearchParams(location.search).get("collection") ?? undefined;
  const [uiState] = createResource(async () =>
    parseUiState(
      collection ? null : await props.transport.uiStateGet(UI_STATE_KEY).catch(() => null),
    ),
  );
  createTheme(document.documentElement, () => settings.get<ThemeSettings>("general"));
  const [systemFonts, setSystemFonts] = createSignal<readonly string[]>([]);
  const ignore = () => {};
  const fonts = createFonts(
    document.documentElement,
    () => settings.get<FontSettings>("fonts"),
    systemFonts,
    {
      write: (path, value) => void settings.set(path, value).catch(ignore),
      reset: (path) => void settings.reset(path).catch(ignore),
    },
  );
  const [info] = createResource(async () => {
    const info = await props.transport.appInfo();
    requestAnimationFrame(() => void props.transport.uiReady());
    return info;
  });
  // Après le premier affichage : la lecture des polices du système ne retarde pas le démarrage.
  requestAnimationFrame(() => {
    props.transport.systemFonts().then(setSystemFonts, ignore);
  });

  // Paramètres appliqués à chaud : langue (`system` : celle du système) et densité.
  createEffect(() => {
    const language = settings.get<string>("general.language");
    const system = info()?.systemLanguage;
    if (language && language !== "system") i18n.setLanguage(negotiate([language]));
    else if (system) i18n.setLanguage(negotiate([system]));
  });
  createEffect(() => {
    document.documentElement.dataset.density =
      settings.get<string>("general.density") ?? "comfortable";
    document.documentElement.lang = i18n.language();
  });

  return (
    <AppContext.Provider
      value={{ i18n, transport: props.transport, fonts, settings, systemFonts, collections, trees }}
    >
      <div class="uf-root" lang={i18n.language()}>
        <Show when={uiState()}>
          {(initial) => (
            <Shell
              info={info()}
              initial={initial()}
              persist={!collection}
              collection={collection}
            />
          )}
        </Show>
      </div>
    </AppContext.Provider>
  );
}
