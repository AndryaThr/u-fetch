import {
  createEffect,
  createMemo,
  createSignal,
  Match,
  onCleanup,
  onMount,
  Show,
  Switch,
} from "solid-js";
import type { AppInfo, CollectionInfo, CoreError, IndexEntry } from "../bindings";
import { RequestEditor } from "../request/RequestEditor";
import { CollectionView } from "../collections/CollectionView";
import { SearchView } from "../search/SearchView";
import { Tree } from "../tree/Tree";
import { collectionRef } from "../collections/store";
import { useApp } from "../context";
import type { IconName } from "../icons";
import { Illustration } from "../illustrations";
import { zoneOf } from "../theme/fonts";
import { UI_STATE_KEY, type UiState } from "../uiState";
import { SettingsView } from "../settings/SettingsView";
import { StartView } from "../views/StartView";
import { CommandPalette, type PaletteEntry } from "./CommandPalette";
import { ACTIONS, actionOf, keymapWith, type Action, type KeyBinding } from "./keymap";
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
  "settings.open": "app.settings",
  "search.open": "action.search-all",
  "split.toggle": "app.layout",
};

const TAB_ICONS: Record<Tab["kind"], IconName> = {
  start: "tab.start",
  settings: "app.settings",
  collection: "collection.open",
  search: "action.search",
  request: "protocol.http",
};

const COLLECTION_TAB = "collection:";
const REQUEST_TAB = "request:";

/** Clé d'onglet `request:<collection>:<id>` → identifiants. */
function requestTarget(key: string): { collectionId: string; requestId: string } {
  const rest = key.slice(REQUEST_TAB.length);
  const at = rest.indexOf(":");
  return { collectionId: rest.slice(0, at), requestId: rest.slice(at + 1) };
}

/**
 * Coque commune : barre latérale, onglets, barre d'état, palette `Ctrl+K` et
 * raccourcis. `initial` : état restauré (uiState.ts), réenregistré à chaque
 * changement si `persist`. `collection` : collection à ouvrir au démarrage
 * (fenêtre ouverte pour elle).
 */
export function Shell(props: {
  info?: AppInfo;
  initial: UiState;
  persist: boolean;
  collection?: string;
}) {
  const { i18n, transport, fonts, settings, collections } = useApp();
  const { t } = i18n;
  const tabs = createTabs(props.initial.tabs);
  const [sidebar, setSidebar] = createSignal(props.initial.sidebar);
  const [split, setSplit] = createSignal(props.initial.requestSplit);
  const [paletteOpen, setPaletteOpen] = createSignal(false);
  const [notice, setNotice] = createSignal<CoreError>();

  createEffect(() => {
    const state = JSON.stringify({
      tabs: tabs.snapshot(),
      sidebar: sidebar(),
      requestSplit: split(),
    });
    if (props.persist) transport.uiStateSet(UI_STATE_KEY, state).catch(() => {});
  });

  // Collection de la barre latérale : celle de l'onglet actif (collection ou requête).
  const [current, setCurrent] = createSignal<string>();
  createEffect(() => {
    const tab = tabs.tabs().find((t) => t.key === tabs.active());
    if (tab?.kind === "collection") setCurrent(tab.key.slice(COLLECTION_TAB.length));
    else if (tab?.kind === "request") setCurrent(requestTarget(tab.key).collectionId);
  });
  const currentCollection = () => {
    const id = current();
    return id ? collections.byId(id) : undefined;
  };
  const openSearch = () => tabs.open({ key: "search", kind: "search" });

  const showCollection = (c: CollectionInfo) =>
    tabs.open({ key: `${COLLECTION_TAB}${c.id}`, kind: "collection", title: c.name });
  const openRequest = (collectionId: string, entry: IndexEntry) =>
    tabs.open({
      key: `${REQUEST_TAB}${collectionId}:${entry.id}`,
      kind: "request",
      title: entry.name,
    });
  // `general.collections.openIn` : onglet de cette fenêtre ou nouvelle fenêtre.
  const openCollection = (c: CollectionInfo) => {
    if (settings.get<string>("general.collections.openIn") === "new-window") {
      transport.openWindow(c.id).catch((error: CoreError) => setNotice(error));
    } else showCollection(c);
    collections.opened(collectionRef(c.id)).catch(() => {});
  };
  // Fenêtre ouverte pour une collection : l'ouvrir dès que la liste est lue.
  let pending = props.collection;
  createEffect(() => {
    const c = pending ? collections.byId(pending) : undefined;
    if (!c) return;
    pending = undefined;
    showCollection(c);
  });

  const newTab = () => tabs.open({ key: `start-${crypto.randomUUID()}`, kind: "start" });
  const withActive = (run: (key: string) => void) => () => {
    const key = tabs.active();
    if (key) run(key);
  };
  // Zone qui a le focus ; `0` : taille par défaut.
  const zoom = (delta: number) => () => {
    const zone = zoneOf(document.activeElement);
    if (delta === 0) void settings.reset(`fonts.${zone}.size`).catch(() => {});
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
    "density.toggle": () => {
      const density = settings.get<string>("general.density");
      void settings
        .set("general.density", density === "compact" ? "comfortable" : "compact")
        .catch(() => {});
    },
    "zoom.in": zoom(1),
    "zoom.out": zoom(-1),
    "zoom.reset": zoom(0),
    "window.new": () => {
      transport.openWindow(null).catch((error: CoreError) => setNotice(error));
    },
    "settings.open": () => tabs.open({ key: "settings", kind: "settings" }),
    "search.open": openSearch,
    "split.toggle": () =>
      setSplit((s) => ({
        ...s,
        orientation: s.orientation === "horizontal" ? "vertical" : "horizontal",
      })),
  };

  const keymap = createMemo(() => keymapWith(settings.get<KeyBinding[]>("shortcuts")));
  const label = (action: Action) => t(`action-${action.replace(".", "-")}`);
  const entries = (): PaletteEntry[] =>
    ACTIONS.filter((action) => action !== "palette.open").map((action) => ({
      id: action,
      label: label(action),
      shortcut: keymap()[action],
      icon: ACTION_ICONS[action],
      run: handlers[action],
    }));

  const onKeyDown = (e: KeyboardEvent) => {
    const action = actionOf(e, keymap());
    // `Ctrl+1…9` : collection favorite de ce rang.
    if (!action && e.ctrlKey && !e.altKey && !e.shiftKey && /^[1-9]$/.test(e.key)) {
      const c = collections.favoriteCollections()[Number(e.key) - 1];
      if (c && !c.missing) {
        e.preventDefault();
        openCollection(c);
      }
      return;
    }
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

  const title = (tab: Tab) => tab.title ?? t(`tab-${tab.kind}`);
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
          <Show
            when={currentCollection() && current()}
            keyed
            fallback={
              <div class="uf-empty">
                <Illustration name="no-collection" />
                <p class="uf-muted">{t("sidebar-empty")}</p>
              </div>
            }
          >
            {(id) => (
              <Tree
                collectionId={id}
                name={currentCollection()?.name ?? ""}
                onSearch={openSearch}
                onOpenRequest={(entry) => openRequest(id, entry)}
              />
            )}
          </Show>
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
              <p class="uf-muted">{t("tabs-empty", { shortcut: keymap()["tab.new"] ?? "" })}</p>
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
                  <StartView info={props.info} keymap={keymap()} onOpen={openCollection} />
                </Match>
                <Match when={tab.kind === "collection"}>
                  <CollectionView id={tab.key.slice(COLLECTION_TAB.length)} />
                </Match>
                <Match when={tab.kind === "search"}>
                  <SearchView collectionId={current()} onOpen={openCollection} />
                </Match>
                <Match when={tab.kind === "settings"}>
                  <SettingsView />
                </Match>
                <Match when={tab.kind === "request"}>
                  {(() => {
                    const target = requestTarget(tab.key);
                    return (
                      <RequestEditor
                        collectionId={target.collectionId}
                        requestId={target.requestId}
                        splitOrientation={split().orientation}
                        splitSize={split().size}
                        onSplitResize={(size) => setSplit((s) => ({ ...s, size }))}
                      />
                    );
                  })()}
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
          {label("palette.open")} <kbd>{keymap()["palette.open"]}</kbd>
        </button>
      </footer>
      <Show when={paletteOpen()}>
        <CommandPalette entries={entries()} onClose={() => setPaletteOpen(false)} />
      </Show>
    </div>
  );
}
