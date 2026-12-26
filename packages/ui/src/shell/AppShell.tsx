import { useEffect, useEffectEvent, useRef, useState, useSyncExternalStore } from "react";
import { AgentConfirm, AutomationView, GitBar, GitQuestion, SettingsView } from "../advanced";
import type { AppInfo, CollectionInfo, CoreError, IndexEntry } from "../bindings";
import { collectionRef } from "../collections/store";
import { useApp } from "../context";
import { DesktopOnly, MoreDialog, useEssential } from "../essential";
import { FeedbackDialog } from "../feedback/FeedbackDialog";
import { Icon, type IconName } from "../icons";
import { useSignal } from "../reactive";
import { RequestView } from "../request/RequestView";
import { QuickSettings } from "../settings/QuickSettings";
import { siteUrl } from "../site";
import { zoneOf } from "../theme/fonts";
import { TreePane } from "../tree/TreePane";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Pane } from "../ui/pane";
import { seenKey, unseen } from "../panel/notes";
import { SidePanel } from "../panel/SidePanel";
import { Empty } from "../ui/empty";
import { ErrorText } from "../ui/notice";
import { Method } from "../ui/method";
import { Panel, PanelGroup, PanelHandle } from "../ui/resizable";
import { UI_STATE_KEY, type UiState } from "../uiState";
import { CollectionView } from "../views/CollectionView";
import { VariableScope } from "../variables/scope";
import { VariablesDialog } from "../variables/VariablesDialog";
import { SearchView } from "../views/SearchView";
import { StartView } from "../views/StartView";
import { CommandPalette, type PaletteEntry } from "./CommandPalette";
import { ACTIONS, actionOf, keymapWith, type Action, type KeyBinding } from "./keymap";
import { createTabs, type Tab } from "./tabs";
import { panelId, tabId, TabStrip } from "./TabStrip";
import { ESSENTIAL_TOOLS, ToolDialog, TOOLS, type Tool } from "./tools";

const ACTION_ICONS: Partial<Record<Action, IconName>> = {
  "tab.new": "action.new",
  "tab.close": "action.close",
  "tab.reopen": "action.reopen",
  "tab.pin": "action.pin",
  "sidebar.toggle": "app.sidebar",
  "panel.toggle": "app.panel",
  "density.toggle": "app.density",
  "settings.open": "app.settings",
  "search.open": "action.search",
  "split.toggle": "layout.columns",
};

const TAB_ICONS: Record<Tab["kind"], IconName> = {
  start: "app.home",
  settings: "app.settings",
  collection: "collection.open",
  search: "action.search",
  request: "protocol.http",
  automation: "app.automation",
};

const COLLECTION_TAB = "collection:";
const ignore = () => {};

/** Sous cette largeur, le panneau latéral passe par-dessus le contenu. */
const NARROW = 1000;
const onResizeWindow = (listener: () => void) => {
  window.addEventListener("resize", listener);
  return () => window.removeEventListener("resize", listener);
};
const useNarrow = () => useSyncExternalStore(onResizeWindow, () => window.innerWidth < NARROW);

/** Clé d'onglet `<type>:<collection>:<id>` (requête, automatisation) → identifiants. */
function itemTarget(key: string) {
  const [, collectionId = "", ...id] = key.split(":");
  return { collectionId, itemId: id.join(":") };
}

const isItem = (tab: Tab | undefined): tab is Tab =>
  tab?.kind === "request" || tab?.kind === "automation";

/** Collection d'un onglet, s'il en désigne une. */
function collectionOf(tab: Tab | undefined): string | undefined {
  if (tab?.kind === "collection") return tab.key.slice(COLLECTION_TAB.length);
  if (isItem(tab)) return itemTarget(tab.key).collectionId;
  return undefined;
}

/**
 * Coque (plan 77, §4.1) : en-tête, puis rail, arbre et contenu, jointifs et
 * séparés par un trait. `initial` : état restauré, réenregistré à
 * chaque changement si `persist`. `collection` : collection à ouvrir au
 * démarrage (fenêtre ouverte pour elle).
 */
export function AppShell({
  info,
  initial,
  persist,
  collection,
}: {
  info?: AppInfo;
  initial: UiState;
  persist: boolean;
  collection?: string;
}) {
  const {
    i18n,
    transport,
    fonts,
    settings,
    collections,
    runs,
    automations,
    language,
    environments,
    navigation,
    trees,
    feedback,
  } = useApp();
  const editing = useSignal(environments.editing);
  const { t } = i18n;
  const essential = useEssential();
  const [tabs] = useState(() => createTabs(initial.tabs));
  const list = useSignal(tabs.tabs);
  const activeKey = useSignal(tabs.active);
  const known = useSignal(collections.list);
  const collectionsError = useSignal(collections.error);
  useSignal(settings.effective);
  const [sidebar, setSidebar] = useState(initial.sidebar);
  const [split, setSplit] = useState(initial.requestSplit);
  const [panel, setPanel] = useState(initial.panel);
  const narrow = useNarrow();
  const [rail, setRail] = useState(initial.rail);
  const [tool, setTool] = useState<Tool>();
  const [paletteOpen, setPaletteOpen] = useState(false);
  /** Dialogues de la version web réduite. */
  const [web, setWeb] = useState<"settings" | "more">();
  /** Dernière erreur de chaque action : la réussir l'efface. */
  const [failures, setFailures] = useState<ReadonlyMap<string, CoreError>>(new Map());
  const attempt = (action: string, done: Promise<unknown>) => {
    const settle = (error?: CoreError) =>
      setFailures((map) => {
        if (!error && !map.has(action)) return map;
        const next = new Map(map);
        next.delete(action);
        if (error) next.set(action, error);
        return next;
      });
    done.then(() => settle(), settle);
  };

  useEffect(() => {
    if (!persist) return;
    const state: UiState = {
      tabs: { tabs: [...list], active: activeKey },
      rail,
      sidebar,
      requestSplit: split,
      panel,
    };
    transport.uiStateSet(UI_STATE_KEY, JSON.stringify(state)).catch(ignore);
  }, [persist, transport, list, activeKey, rail, sidebar, split, panel]);

  // Un onglet fermé libère sa réponse.
  useEffect(() => {
    const open = (kind: Tab["kind"]) =>
      list.filter((tab) => tab.kind === kind).map((tab) => itemTarget(tab.key));
    runs.keep(open("request").map(({ itemId, ...rest }) => ({ ...rest, requestId: itemId })));
    automations.keep(open("automation"));
  }, [runs, automations, list]);

  // Le contenu ou l'arbre qui avait le focus a disparu : le rendre à l'onglet actif.
  useEffect(() => {
    if (document.activeElement && document.activeElement !== document.body) return;
    document.getElementById(tabId(activeKey ?? ""))?.focus();
  }, [activeKey, sidebar.visible, panel.visible]);

  const active = list.find((tab) => tab.key === activeKey);
  // L'arbre reste sur la dernière collection vue quand l'onglet actif n'en a pas.
  const ofTab = collectionOf(active);
  const [last, setLast] = useState(ofTab);
  if (ofTab && ofTab !== last) setLast(ofTab);
  const current = known.find((c) => c.id === (ofTab ?? last));

  const showCollection = (c: CollectionInfo) =>
    tabs.open({ key: `${COLLECTION_TAB}${c.id}`, kind: "collection", title: c.name });
  const openCollection = (c: CollectionInfo) => {
    if (settings.get<string>("general.collections.openIn") === "new-window") {
      attempt("window", transport.openWindow(c.id));
    } else showCollection(c);
    collections.opened(collectionRef(c.id)).catch(ignore);
  };
  const openItem = (collectionId: string, entry: IndexEntry) => {
    const kind = entry.kind === "automation" ? "automation" : "request";
    tabs.open({ key: `${kind}:${collectionId}:${entry.id}`, kind, title: entry.name });
  };

  // Élément montré à la main dans le panneau, jusqu'au changement d'onglet.
  const [inspected, setInspected] = useState<{ key?: string; itemId?: string }>();
  const shownItem =
    inspected && inspected.key === activeKey
      ? inspected.itemId
      : isItem(active)
        ? itemTarget(active.key).itemId
        : undefined;
  const inspectById = useEffectEvent((collectionId: string, itemId?: string) => {
    if (collectionId !== current?.id) {
      const c = known.find((one) => one.id === collectionId);
      if (!c) return;
      showCollection(c);
    }
    setInspected({ key: tabs.active(), itemId });
    setPanel((p) => ({ ...p, visible: true }));
  });

  // Citation cliquée dans une description ou une note.
  const openById = useEffectEvent((collectionId: string, itemId: string) => {
    const entry = trees
      .get(collectionId)
      .entries()
      .find((e) => e.id === itemId);
    if (entry?.kind === "folder") inspectById(collectionId, itemId);
    else if (entry) openItem(collectionId, entry);
  });
  useEffect(
    () =>
      navigation.handle({
        openItem: (...target) => openById(...target),
        inspect: (...target) => inspectById(...target),
        showSection: (section) => setPanel((p) => ({ ...p, visible: true, section })),
      }),
    [navigation],
  );

  // Fenêtre ouverte pour une collection : l'ouvrir dès que la liste est lue.
  const pending = useRef(collection);
  const openPending = useEffectEvent(() => {
    const c = known.find((item) => item.id === pending.current);
    if (!c) return;
    pending.current = undefined;
    showCollection(c);
  });
  useEffect(() => openPending(), [known]);

  const openStart = () => {
    const start = list.find((tab) => tab.kind === "start");
    if (start) tabs.activate(start.key);
    else newTab();
  };
  const newTab = () => tabs.open({ key: `start-${crypto.randomUUID()}`, kind: "start" });
  const withActive = (run: (key: string) => void) => () => {
    if (activeKey) run(activeKey);
  };
  // Zone qui a le focus ; `0` : taille par défaut.
  const zoom = (delta: number) => () => {
    const zone = zoneOf(document.activeElement);
    if (delta === 0) void settings.reset(`fonts.${zone}.size`).catch(ignore);
    else fonts.zoom(zone, delta);
  };
  const toggleSetting = (path: string, value: string) =>
    attempt("settings", settings.set(path, value));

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
    "panel.toggle": () => setPanel((p) => ({ ...p, visible: !p.visible })),
    "density.toggle": () =>
      toggleSetting(
        "general.density",
        settings.get<string>("general.density") === "compact" ? "comfortable" : "compact",
      ),
    "zoom.in": zoom(1),
    "zoom.out": zoom(-1),
    "zoom.reset": zoom(0),
    "window.new": () => attempt("window", transport.openWindow(null)),
    "settings.open": () =>
      essential ? setWeb("settings") : tabs.open({ key: "settings", kind: "settings" }),
    "search.open": () => tabs.open({ key: "search", kind: "search" }),
    "split.toggle": () =>
      setSplit((s) => ({
        // La taille vaut pour l'autre axe : repartir d'une valeur sûre.
        size: 360,
        orientation: s.orientation === "horizontal" ? "vertical" : "horizontal",
      })),
  };

  const keymap = keymapWith(settings.get<KeyBinding[]>("shortcuts"));
  // Un seul onglet du navigateur a le cœur : pas de seconde fenêtre.
  if (essential) keymap["window.new"] = undefined;
  const label = (action: Action) => t(`action-${action.replace(".", "-")}`);
  const hint = (action: Action) =>
    keymap[action] ? `${label(action)} (${keymap[action]})` : label(action);
  const feedbackAvailable = useSignal(feedback.available);
  const feedbackOpened = useSignal(feedback.opened) !== undefined;
  const openHelp = () =>
    attempt("help", transport.openExternal(siteUrl(language, "docs/getting-started/")));
  // Outils de la collection courante ; sans collection, il n'y a rien à ouvrir.
  const tools = current && !current.missing ? (essential ? ESSENTIAL_TOOLS : TOOLS) : [];
  const entries: PaletteEntry[] = [
    ...ACTIONS.filter(
      (action) => action !== "palette.open" && !(essential && action === "window.new"),
    ).map((action) => ({
      id: action,
      label: label(action),
      shortcut: keymap[action],
      icon: ACTION_ICONS[action],
      run: handlers[action],
    })),
    ...tools.map(({ id, icon, label: text }) => ({
      id,
      label: t(text),
      icon,
      run: () => setTool(id),
    })),
    { id: "help", label: t("app-help"), icon: "app.help", run: openHelp },
    ...(feedbackAvailable
      ? [
          {
            id: "feedback",
            label: t("feedback-open"),
            icon: "app.feedback" as const,
            run: () => feedback.open(),
          },
        ]
      : []),
  ];

  const onKeyDown = useEffectEvent((e: KeyboardEvent) => {
    const action = actionOf(e, keymap);
    // Derrière un dialogue, seuls le zoom et la fermeture de la palette agissent.
    const modal = document.querySelector('[role="dialog"]') !== null;
    if (action) {
      e.preventDefault();
      const allowed = action.startsWith("zoom.") || (action === "palette.open" && paletteOpen);
      if (modal && !allowed) return;
      handlers[action]();
      return;
    }
    // `Ctrl+1…9` : collection favorite de ce rang.
    if (modal || !e.ctrlKey || e.altKey || e.shiftKey || !/^[1-9]$/.test(e.key)) return;
    const c = collections.favoriteCollections()[Number(e.key) - 1];
    if (!c || c.missing) return;
    e.preventDefault();
    openCollection(c);
  });
  // Ctrl+molette : zoome la zone sous le pointeur, pas toute la page.
  const onWheel = useEffectEvent((e: WheelEvent) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    fonts.zoom(zoneOf(e.target as Element), e.deltaY < 0 ? 1 : -1);
  });
  useEffect(() => {
    const key = (e: KeyboardEvent) => onKeyDown(e);
    const wheel = (e: WheelEvent) => onWheel(e);
    window.addEventListener("keydown", key);
    window.addEventListener("wheel", wheel, { passive: false });
    return () => {
      window.removeEventListener("keydown", key);
      window.removeEventListener("wheel", wheel);
    };
  }, []);

  const sidePanel = panel.visible && (
    <SidePanel
      collection={current}
      itemId={shownItem}
      section={panel.section}
      busy={tool !== undefined}
      onSection={(section) => setPanel((p) => ({ ...p, section }))}
      onProject={() => setInspected({ key: activeKey, itemId: undefined })}
      onClose={handlers["panel.toggle"]}
    />
  );
  const dark = document.documentElement.dataset.mode === "dark";

  return (
    <div className="uf-frame flex h-full flex-col">
      <header className="uf-zone bg-bg flex h-10 shrink-0 items-center gap-3 border-b border-border px-3">
        <p className="flex flex-1 items-center gap-2 truncate font-semibold">
          {info?.name}
          {current && (
            <span className="truncate font-normal text-fg-muted">{` / ${current.name}`}</span>
          )}
        </p>
        <button
          type="button"
          className="flex h-7 w-[min(420px,40vw)] cursor-pointer items-center gap-2 rounded-md border border-border bg-bg px-3 text-fg-muted hover:border-fg-muted"
          onClick={handlers["palette.open"]}
        >
          <Icon name="action.search" />
          <span className="flex-1 truncate text-left">{label("palette.open")}</span>
          {keymap["palette.open"] && <kbd>{keymap["palette.open"]}</kbd>}
        </button>
        <div className="flex flex-1 justify-end gap-1">
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("setting-general-theme")}
            title={t("setting-general-theme")}
            onClick={() => toggleSetting("general.theme", dark ? "light" : "dark")}
          >
            <Icon name={dark ? "app.theme-light" : "app.theme-dark"} />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            aria-label={label("density.toggle")}
            title={hint("density.toggle")}
            onClick={handlers["density.toggle"]}
          >
            <Icon name="app.density" />
          </Button>
          <PanelButton
            collectionId={current && !current.missing && !essential ? current.id : undefined}
            hint={hint("panel.toggle")}
            label={label("panel.toggle")}
            open={panel.visible}
            onClick={handlers["panel.toggle"]}
          />
        </div>
      </header>

      <ErrorText
        error={[collectionsError, ...failures.values()]}
        className="border-b border-border bg-bg px-3 py-1.5"
      />

      <div className="uf-row relative flex min-h-0 flex-1">
        <nav
          aria-label={t("sidebar-label")}
          className={cn(
            "uf-zone group/rail relative flex shrink-0 flex-col gap-1 border-r border-border bg-bg p-1.5",
            rail && "w-52",
          )}
        >
          <button
            type="button"
            className="absolute top-3 -right-3 z-10 inline-flex size-6 cursor-pointer items-center justify-center rounded-full border border-border bg-bg-raised text-fg-muted opacity-0 shadow-raised transition-opacity group-hover/rail:opacity-100 hover:text-fg focus-visible:opacity-100 [@media(hover:none)]:opacity-100"
            aria-label={t(rail ? "rail-collapse" : "rail-expand")}
            title={t(rail ? "rail-collapse" : "rail-expand")}
            aria-expanded={rail}
            onClick={() => setRail(!rail)}
          >
            <Icon name="tree.expand" className={cn("size-3.5", rail && "rotate-180")} />
          </button>
          <RailButton icon="app.home" label={t("tab-start")} text={rail} onClick={openStart} />
          <RailButton
            icon="app.collections"
            label={t("rail-collections")}
            hint={hint("sidebar.toggle")}
            text={rail}
            pressed={sidebar.visible}
            onClick={handlers["sidebar.toggle"]}
          />
          <RailButton
            icon="action.search"
            label={t("rail-search")}
            hint={hint("search.open")}
            text={rail}
            onClick={handlers["search.open"]}
          />
          {tools.length > 0 && <hr className="my-1 w-full border-border" />}
          {/* Seuls les outils défilent : l'aide et les paramètres restent visibles. */}
          <div className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto">
            {tools.map(({ id, icon, label: text }) => (
              <RailButton
                key={id}
                icon={icon}
                label={t(text)}
                text={rail}
                onClick={() => setTool(id)}
              />
            ))}
          </div>
          {essential && (
            <RailButton
              icon="status.info"
              label={t("more-title")}
              text={rail}
              onClick={() => setWeb("more")}
            />
          )}
          <RailButton icon="app.help" label={t("app-help")} text={rail} onClick={openHelp} />
          {feedbackAvailable && (
            <RailButton
              icon="app.feedback"
              label={t("feedback-open")}
              text={rail}
              onClick={() => feedback.open()}
            />
          )}
          <RailButton
            icon="app.settings"
            label={t("rail-settings")}
            hint={hint("settings.open")}
            text={rail}
            onClick={handlers["settings.open"]}
          />
        </nav>

        <PanelGroup orientation="horizontal" className="min-w-0 flex-1">
          {sidebar.visible && (
            <>
              <Panel
                id="tree"
                className="flex"
                defaultSize={sidebar.width}
                minSize={180}
                maxSize={600}
                groupResizeBehavior="preserve-pixel-size"
                onResize={({ inPixels }) => {
                  const width = Math.round(inPixels);
                  if (!width) return;
                  setSidebar((s) => (s.width === width ? s : { ...s, width }));
                }}
              >
                <aside
                  aria-label={t("collections-title")}
                  className="uf-anim-appear uf-zone flex min-w-0 flex-1"
                >
                  <TreePane
                    key={current?.id ?? ""}
                    collection={current}
                    openedId={isItem(active) ? itemTarget(active.key).itemId : undefined}
                    onOpenCollection={openCollection}
                    onOpenItem={openItem}
                  />
                </aside>
              </Panel>
              <PanelHandle
                orientation="horizontal"
                aria-label={t("sidebar-resize")}
                className="uf-seam"
              />
            </>
          )}
          <Panel id="content" minSize={320} className="flex">
            <main className="uf-zone flex min-w-0 flex-1 flex-col bg-bg">
              <TabStrip
                tabs={tabs}
                title={(tab) => tab.title ?? t(`tab-${tab.kind}`)}
                detail={(tab) =>
                  isItem(tab) ? known.find((c) => c.id === collectionOf(tab))?.name : undefined
                }
                marker={(tab) => <TabMarker tab={tab} />}
                movable={!essential}
                onNew={newTab}
              />
              {active ? (
                <div
                  key={active.key}
                  role="tabpanel"
                  id={panelId(active.key)}
                  aria-labelledby={tabId(active.key)}
                  className="flex min-h-0 flex-1 flex-col"
                >
                  {active.kind === "start" && <StartView keymap={keymap} onOpen={openCollection} />}
                  {active.kind === "settings" && <SettingsView collectionId={current?.id} />}
                  {active.kind === "search" && (
                    <SearchView collectionId={current?.id} onOpenRequest={openItem} />
                  )}
                  {active.kind === "collection" && (
                    <CollectionView
                      id={collectionOf(active)!}
                      onOpen={openCollection}
                      onOpenRequest={(entry) => openItem(collectionOf(active)!, entry)}
                      onRemoved={() => {
                        // Ses requêtes ouvertes n'ont plus rien à montrer.
                        for (const tab of list)
                          if (collectionOf(tab) === collectionOf(active)) tabs.close(tab.key);
                      }}
                    />
                  )}
                  {active.kind === "request" && (
                    <VariableScope {...itemTarget(active.key)}>
                      <RequestView
                        collectionId={collectionOf(active)!}
                        requestId={itemTarget(active.key).itemId}
                        split={split}
                        onSplitToggle={handlers["split.toggle"]}
                        onSplitResize={(size) =>
                          setSplit((s) => (s.size === size ? s : { ...s, size }))
                        }
                      />
                    </VariableScope>
                  )}
                  {active.kind === "automation" && essential && <DesktopOnly />}
                  {active.kind === "automation" && !essential && (
                    <VariableScope {...itemTarget(active.key)} runtime>
                      <AutomationView
                        collectionId={collectionOf(active)!}
                        automationId={itemTarget(active.key).itemId}
                      />
                    </VariableScope>
                  )}
                </div>
              ) : (
                <Pane className="flex-1">
                  <Empty
                    illustration="welcome"
                    text={t("tabs-empty", { shortcut: keymap["tab.new"] ?? "" })}
                  />
                </Pane>
              )}
            </main>
          </Panel>
          {sidePanel && !narrow && (
            <>
              <PanelHandle
                orientation="horizontal"
                aria-label={t("panel-resize")}
                className="uf-seam"
              />
              <Panel
                id="side"
                className="flex"
                defaultSize={panel.width}
                minSize={260}
                maxSize={720}
                groupResizeBehavior="preserve-pixel-size"
                onResize={({ inPixels }) => {
                  const width = Math.round(inPixels);
                  if (!width) return;
                  setPanel((p) => (p.width === width ? p : { ...p, width }));
                }}
              >
                {sidePanel}
              </Panel>
            </>
          )}
        </PanelGroup>
        {sidePanel && narrow && (
          <div
            className="uf-anim-appear absolute inset-y-0 right-0 z-20 flex max-w-[calc(100%-3rem)] border-l border-border shadow-raised"
            style={{ width: panel.width }}
            onKeyDown={(e) => {
              if (e.key === "Escape" && !e.defaultPrevented) handlers["panel.toggle"]();
            }}
          >
            {sidePanel}
          </div>
        )}
      </div>
      {current && !current.missing && !essential && (
        <GitBar
          key={current.id}
          dialogOpen={tool === "git"}
          collection={current}
          onOpen={() => setTool("git")}
        />
      )}
      {tool && current && (
        <ToolDialog tool={tool} collectionId={current.id} onClose={() => setTool(undefined)} />
      )}
      {editing && (
        <VariablesDialog
          collectionId={editing.collectionId}
          target={editing}
          onClose={() => environments.edit(undefined)}
        />
      )}
      {!essential && (
        <>
          <AgentConfirm />
          <GitQuestion />
        </>
      )}
      {feedbackOpened && <FeedbackDialog />}
      {web === "settings" && <QuickSettings onClose={() => setWeb(undefined)} />}
      {web === "more" && <MoreDialog onClose={() => setWeb(undefined)} />}
      {paletteOpen && <CommandPalette entries={entries} onClose={() => setPaletteOpen(false)} />}
    </div>
  );
}

/** Bouton du rail : son icône, et son libellé si `text`. */
function RailButton({
  icon,
  label,
  hint = label,
  text = false,
  pressed,
  onClick,
}: {
  icon: IconName;
  label: string;
  /** Bulle d'aide, quand elle en dit plus que le libellé (raccourci). */
  hint?: string;
  text?: boolean;
  pressed?: boolean;
  onClick(): void;
}) {
  return (
    <Button
      variant="ghost"
      size="icon"
      className={cn(text && "w-full justify-start gap-2.5 px-2")}
      aria-label={text ? undefined : hint}
      title={hint}
      aria-pressed={pressed}
      onClick={onClick}
    >
      <Icon name={icon} />
      {text && <span className="uf-anim-appear truncate">{label}</span>}
    </Button>
  );
}

/** Bouton du panneau latéral ; un point signale des notes arrivées avec un pull. */
function PanelButton({
  collectionId,
  label,
  hint,
  open,
  onClick,
}: {
  collectionId?: string;
  label: string;
  hint: string;
  open: boolean;
  onClick(): void;
}) {
  const { i18n } = useApp();
  return (
    <Button
      variant="ghost"
      size="icon"
      className="relative"
      aria-label={label}
      aria-pressed={open}
      title={hint}
      onClick={onClick}
    >
      <Icon name="app.panel" />
      {collectionId && <NewNotes collectionId={collectionId} label={i18n.t("notes-arrived")} />}
    </Button>
  );
}

function NewNotes({ collectionId, label }: { collectionId: string; label: string }) {
  const { trees, kept } = useApp();
  const notes = useSignal(trees.get(collectionId).notes);
  const seen = useSignal(kept.values)[seenKey(collectionId)] as readonly string[] | undefined;
  if (unseen(notes, seen).length === 0) return null;
  return (
    <span
      role="img"
      aria-label={label}
      title={label}
      className="absolute top-1 right-1 size-2 rounded-full bg-primary"
    />
  );
}

/** Méthode de la requête ouverte, sinon icône du type d'onglet. */
function TabMarker({ tab }: { tab: Tab }) {
  if (tab.kind === "request") {
    const { collectionId, itemId } = itemTarget(tab.key);
    return <RequestMarker collectionId={collectionId} requestId={itemId} />;
  }
  return <Icon name={TAB_ICONS[tab.kind]} />;
}

function RequestMarker({ collectionId, requestId }: { collectionId: string; requestId: string }) {
  const entries = useSignal(useApp().trees.get(collectionId).entries);
  const method = entries.find((e) => e.id === requestId)?.method;
  return method ? <Method method={method} /> : <Icon name="protocol.http" />;
}
