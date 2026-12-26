import { useEffect, useState } from "react";
import { createAutomationRuns } from "./automation/runs";
import type { AppInfo } from "./bindings";
import { createCollections } from "./collections/store";
import { AppContext, type AppServices } from "./context";
import { createEnvironments } from "./environments/store";
import { createFeatures, FeatureNotice } from "./features";
import { createI18n, negotiate } from "./i18n";
import { createNavigation } from "./navigation";
import { createSignal, derive, useSignal, watch, type Setter } from "./reactive";
import { createDrafts } from "./request/drafts";
import { createRuns } from "./request/runs";
import { createAgents } from "./settings/agents";
import { createSettings } from "./settings/settings";
import { AppShell } from "./shell/AppShell";
import { createTheme, type ThemeSettings } from "./theme/apply";
import { createFonts, type FontSettings } from "./theme/fonts";
import { createThemes } from "./theme/themes";
import type { Transport } from "./transport";
import { createTrees } from "./tree/store";
import { createLookups } from "./variables/lookup";
import {
  createKept,
  createPanes,
  DEFAULT_UI_STATE,
  PANEL_KEY,
  PANES_KEY,
  parseUiState,
  UI_STATE_KEY,
  type UiState,
} from "./uiState";

const ignore = () => {};

interface Runtime extends Omit<AppServices, "language"> {
  setSystemFonts: Setter<readonly string[]>;
  setSystemLanguage: Setter<string | undefined>;
  dispose(): void;
}

/** Services de la fenêtre, créés une fois ; thème, polices, langue et densité suivent les paramètres. */
function createRuntime(transport: Transport): Runtime {
  const root = document.documentElement;
  const i18n = createI18n(negotiate(navigator.languages));
  const settings = createSettings(transport);
  const agents = createAgents(transport, settings);
  // Un hôte réduit (la page web seule) reste sans transitions.
  root.dataset.motion = transport.missing ? "off" : "on";
  const themes = createThemes(transport);
  const [systemFonts, setSystemFonts] = createSignal<readonly string[]>([]);
  const [systemLanguage, setSystemLanguage] = createSignal<string>();
  const stopTheme = createTheme(
    root,
    derive([settings.effective], () => settings.get<ThemeSettings>("general")),
    themes.custom,
  );
  const fonts = createFonts(
    root,
    derive([settings.effective], () => settings.get<FontSettings>("fonts")),
    systemFonts,
    {
      write: (path, value) => void settings.set(path, value).catch(ignore),
      reset: (path) => void settings.reset(path).catch(ignore),
    },
  );
  const stopGeneral = watch([settings.effective, systemLanguage], () => {
    const wanted = settings.get<string>("general.language");
    const language = wanted && wanted !== "system" ? wanted : systemLanguage();
    if (language) i18n.setLanguage(negotiate([language]));
    root.lang = i18n.language();
    root.dataset.density = settings.get<string>("general.density") ?? "comfortable";
  });
  const environments = createEnvironments(transport);
  const trees = createTrees(transport);
  return {
    i18n,
    transport,
    fonts,
    settings,
    agents,
    themes,
    navigation: createNavigation(),
    features: createFeatures(transport.missing),
    panes: createPanes((text) => void transport.uiStateSet(PANES_KEY, text).catch(ignore)),
    kept: createKept((text) => void transport.uiStateSet(PANEL_KEY, text).catch(ignore)),
    systemFonts,
    setSystemFonts,
    setSystemLanguage,
    collections: createCollections(transport),
    trees,
    drafts: createDrafts(transport, trees),
    runs: createRuns(transport),
    automations: createAutomationRuns(transport),
    environments,
    lookups: createLookups(transport, environments),
    dispose() {
      agents.dispose();
      stopTheme();
      stopGeneral();
      fonts.dispose();
    },
  };
}

export function App({ transport }: { transport: Transport }) {
  const [runtime] = useState(() => createRuntime(transport));
  // Fenêtre ouverte pour une collection (`?collection=<id>`) : son état n'est pas
  // enregistré, pour ne pas écraser celui de la fenêtre principale.
  const [collection] = useState(
    () => new URLSearchParams(location.search).get("collection") ?? undefined,
  );
  const [initial, setInitial] = useState<UiState>();
  const [info, setInfo] = useState<AppInfo>();
  // Un nouvel objet de contexte à chaque langue : tous les textes se réaffichent.
  const language = useSignal(runtime.i18n.language);

  useEffect(() => runtime.dispose, [runtime]);

  useEffect(() => {
    const read = collection ? Promise.resolve(null) : transport.uiStateGet(UI_STATE_KEY);
    const panes = transport.uiStateGet(PANES_KEY).catch(() => null);
    const kept = transport.uiStateGet(PANEL_KEY).catch(() => null);
    void Promise.all([read.catch(() => null), panes, kept, runtime.settings.loaded]).then(
      ([text, sizes, values]) => {
        runtime.panes.load(sizes);
        runtime.kept.load(values);
        const state = parseUiState(text);
        const empty = runtime.settings.get<string>("general.startup") === "empty";
        setInitial(empty ? { ...state, tabs: DEFAULT_UI_STATE.tabs } : state);
      },
    );
    transport.appInfo().then((value) => {
      setInfo(value);
      runtime.setSystemLanguage(value.systemLanguage);
    }, ignore);
  }, [transport, runtime, collection]);

  const shown = initial !== undefined;
  useEffect(() => {
    if (!shown) return;
    const frame = requestAnimationFrame(() => {
      void transport.uiReady();
      // Après le premier affichage : ne retarde pas le démarrage.
      transport.systemFonts().then(runtime.setSystemFonts, ignore);
    });
    return () => cancelAnimationFrame(frame);
  }, [shown, transport, runtime]);

  return (
    <AppContext.Provider value={{ ...runtime, language }}>
      <div className="uf-root" data-zone="ui" lang={language}>
        {initial && (
          <AppShell info={info} initial={initial} persist={!collection} collection={collection} />
        )}
        <FeatureNotice />
      </div>
    </AppContext.Provider>
  );
}
