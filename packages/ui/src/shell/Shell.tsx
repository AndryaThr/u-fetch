import { createEffect, createSignal, Match, onCleanup, onMount, Show, Switch } from "solid-js";
import type { AppInfo, CoreError } from "../bindings";
import { useApp } from "../context";
import type { IconName } from "../icons";
import { Illustration } from "../illustrations";
import { DEFAULT_FONTS, zoneOf } from "../theme/fonts";
import { persistUiState, type UiState } from "../uiState";
import { AppearanceView } from "../views/AppearanceView";
import { StartView } from "../views/StartView";
import { CommandPalette, type PaletteEntry } from "./CommandPalette";
import { ACTIONS, actionOf, DEFAULT_KEYMAP, type Action } from "./keymap";
import { Splitter } from "./Splitter";
import { createTabs, type Tab } from "./tabs";
import { panelId, TabBar, tabId } from "./TabBar";

const ACTION_ICONS: Partial<Record<Action, IconName>> = {
  "palette.open": "app.command",
  "tab.new": "action.new",
  "tab.close": "action.close",
  "tab.reopen": "action.reopen",
  "tab.pin": "action.pin",
  "sidebar.toggle": "app.sidebar",
  "density.toggle": "app.layout",
  "zoom.in": "action.zoom-in",
  "zoom.out": "action.zoom-out",
  "window.new": "app.window",
  "appearance.open": "app.fonts",
};

const TAB_ICONS: Record<Tab["kind"], IconName> = {
  start: "tab.start",
  appearance: "app.fonts",
};

/**
 * Coque commune : barre latérale, onglets, barre d'état, palette `Ctrl+K` et
 * raccourcis. `initial` : état restauré (uiState.ts), réenregistré à chaque changement.
 */
export function Shell(props: { info?: AppInfo; initial: UiState }) {
  const { i18n, transport, fonts } = useApp();
  const { t } = i18n;
  const tabs = createTabs(props.initial.tabs);
  const [sidebar, setSidebar] = createSignal(props.initial.sidebar);
  const [density, setDensity] = createSignal(props.initial.density);
  const [paletteOpen, setPaletteOpen] = createSignal(false);
  const [notice, setNotice] = createSignal<CoreError>();

  createEffect(() => {
    document.documentElement.dataset.density = density();
  });
  createEffect(() => {
    persistUiState({ tabs: tabs.snapshot(), sidebar: sidebar(), density: density() });
  });

  const newTab = () => tabs.open({ key: `start-${crypto.randomUUID()}`, kind: "start" });
  const withActive = (run: (key: string) => void) => () => {
    const key = tabs.active();
    if (key) run(key);
  };
  // Zone qui a le focus ; `0` : taille par défaut.
  const zoom = (delta: number) => () => {
    const zone = zoneOf(document.activeElement);
    if (delta === 0) fonts.set(zone, { size: DEFAULT_FONTS[zone].size });
    else fonts.zoom(zone, delta);
  };

  const handlers: Record<Action, () => void> = {
    "palette.open": () => setPaletteOpen((open) => !open),
    "tab.new": newTab,
    "tab.close": withActive(tabs.close),
    "tab.close-others": withActive(tabs.closeOthers),
    "tab.reopen": tabs.reopen,
    "tab.pin": withActive(tabs.togglePin),
    "tab.next": () => tabs.cycle(1),
    "tab.previous": () => tabs.cycle(-1),
    "sidebar.toggle": () => setSidebar((s) => ({ ...s, visible: !s.visible })),
    "density.toggle": () => setDensity((d) => (d === "compact" ? "comfortable" : "compact")),
    "zoom.in": zoom(1),
    "zoom.out": zoom(-1),
    "zoom.reset": zoom(0),
    "window.new": () => {
      transport.openWindow().catch((error: CoreError) => setNotice(error));
    },
    "appearance.open": () => tabs.open({ key: "appearance", kind: "appearance" }),
  };

  const label = (action: Action) => t(`action-${action.replace(".", "-")}`);
  const entries = (): PaletteEntry[] =>
    ACTIONS.filter((action) => action !== "palette.open").map((action) => ({
      id: action,
      label: label(action),
      shortcut: DEFAULT_KEYMAP[action],
      icon: ACTION_ICONS[action],
      run: handlers[action],
    }));

  const onKeyDown = (e: KeyboardEvent) => {
    const action = actionOf(e);
    if (!action) return;
    e.preventDefault();
    handlers[action]();
  };
  // Ctrl+molette : zoome la zone sous le pointeur, pas toute la page.
  const onWheel = (e: WheelEvent) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    fonts.zoom(zoneOf(e.target as Element), e.deltaY < 0 ? 1 : -1);
  };
  onMount(() => {
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("wheel", onWheel, { passive: false });
  });
  onCleanup(() => {
    window.removeEventListener("keydown", onKeyDown);
    window.removeEventListener("wheel", onWheel);
  });

  const title = (tab: Tab) => t(`tab-${tab.kind}`);
  const activeTab = () => tabs.tabs().find((tab) => tab.key === tabs.active());

  return (
    <div
      class="uf-shell"
      data-zone="ui"
      style={{ "--uf-sidebar-width": `${sidebar().width}px` }}
      classList={{ "uf-shell-no-sidebar": !sidebar().visible }}
    >
      <Show when={sidebar().visible}>
        <nav class="uf-sidebar" aria-label={t("sidebar-label")}>
          <div class="uf-empty">
            <Illustration name="no-collection" />
            <p class="uf-muted">{t("sidebar-empty")}</p>
          </div>
        </nav>
        <Splitter
          orientation="vertical"
          label={t("sidebar-resize")}
          size={sidebar().width}
          min={160}
          max={600}
          onResize={(width) => setSidebar((s) => ({ ...s, width }))}
        />
      </Show>
      <main class="uf-main">
        <TabBar tabs={tabs} title={title} icon={(tab) => TAB_ICONS[tab.kind]} onNew={newTab} />
        <Show
          when={activeTab()}
          keyed
          fallback={
            <div class="uf-view uf-empty">
              <Illustration name="welcome" />
              <p class="uf-muted">
                {t("tabs-empty", { shortcut: DEFAULT_KEYMAP["tab.new"] ?? "" })}
              </p>
            </div>
          }
        >
          {(tab) => (
            <section
              class="uf-panel"
              role="tabpanel"
              id={panelId(tab.key)}
              aria-labelledby={tabId(tab.key)}
            >
              <Switch>
                <Match when={tab.kind === "start"}>
                  <StartView info={props.info} />
                </Match>
                <Match when={tab.kind === "appearance"}>
                  <AppearanceView density={density()} onDensity={setDensity} />
                </Match>
              </Switch>
            </section>
          )}
        </Show>
      </main>
      <footer class="uf-statusbar">
        <Show when={props.info}>{(info) => <span>{info().name}</span>}</Show>
        <Show when={notice()}>
          {(error) => (
            <span class="uf-statusbar-error" role="alert">
              {i18n.error(error())}
            </span>
          )}
        </Show>
        <button type="button" class="uf-statusbar-button" onClick={() => setPaletteOpen(true)}>
          {label("palette.open")} <kbd>{DEFAULT_KEYMAP["palette.open"]}</kbd>
        </button>
      </footer>
      <Show when={paletteOpen()}>
        <CommandPalette entries={entries()} onClose={() => setPaletteOpen(false)} />
      </Show>
    </div>
  );
}
