import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { ContextMenu, ContextMenuItem, ContextMenuSeparator } from "../ui/context-menu";
import { HiddenTabs } from "./HiddenTabs";
import type { Tab, Tabs } from "./tabs";

export const tabId = (key: string) => `uf-tab-${key}`;
const TAB_MIME = "application/x-u-fetch-tab";
export const panelId = (key: string) => `uf-panel-${key}`;

/** Onglets coupés ou hors de la bande visible, à un pixel près. */
function hiddenIn(strip: HTMLElement): string {
  const { left, right } = strip.getBoundingClientRect();
  return [...strip.querySelectorAll<HTMLElement>("[data-tab]")]
    .filter((tab) => {
      const box = tab.getBoundingClientRect();
      return box.left < left - 1 || box.right > right + 1;
    })
    .map((tab) => tab.dataset.tab!)
    .join("\n");
}

/** Fait glisser vers leur nouvelle place les onglets qu'une ouverture ou un dépôt a déplacés. */
function useSlide(strip: React.RefObject<HTMLDivElement | null>, order: string) {
  const places = useRef(new Map<string, number>());
  useLayoutEffect(() => {
    const animated =
      document.documentElement.dataset.motion === "on" &&
      !window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    const next = new Map<string, number>();
    for (const tab of strip.current?.querySelectorAll<HTMLElement>("[data-tab]") ?? []) {
      const key = tab.dataset.tab!;
      next.set(key, tab.offsetLeft);
      const shift = (places.current.get(key) ?? tab.offsetLeft) - tab.offsetLeft;
      if (animated && shift)
        tab.animate?.([{ transform: `translateX(${shift}px)` }, { transform: "none" }], {
          duration: 140,
          easing: "ease-out",
        });
    }
    places.current = next;
  }, [strip, order]);
}

/**
 * Onglets ouverts (motif ARIA `tablist`, activation automatique) : flèches,
 * Début/Fin pour se déplacer, Suppr pour fermer, double-clic pour garder un
 * aperçu, clic du milieu pour fermer, clic droit pour en fermer plusieurs. Chacun garde
 * sa largeur ; ceux qui ne tiennent plus passent dans une liste, à la place du bouton +.
 */
export function TabStrip({
  tabs,
  title,
  detail,
  marker,
  movable,
  onNew,
}: {
  tabs: Tabs;
  title(tab: Tab): string;
  /** Collection de l'onglet, dans la liste des onglets cachés. */
  detail(tab: Tab): string | undefined;
  /** Repère à gauche du titre : icône ou méthode HTTP. */
  marker(tab: Tab): ReactNode;
  /** Les onglets se déplacent (glisser-déposer et clic droit). */
  movable: boolean;
  onNew(): void;
}) {
  const { t } = useApp().i18n;
  const list = useSignal(tabs.tabs);
  const active = useSignal(tabs.active);

  const strip = useRef<HTMLDivElement>(null);
  const order = list.map((tab) => tab.key).join("\n");
  useSlide(strip, order);
  const [hidden, setHidden] = useState("");
  // `Ctrl+Tab`, la palette ou une fenêtre rétrécie : l'onglet actif peut être hors
  // de la bande visible. L'observateur se déclenche aussi une fois au départ.
  useEffect(() => {
    const element = strip.current;
    if (!element) return;
    const measure = () => setHidden(hiddenIn(element));
    const observer = new ResizeObserver(() => {
      document
        .getElementById(tabId(active ?? ""))
        ?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
      measure();
    });
    observer.observe(element);
    // Un titre qui change ne redimensionne pas la bande, seulement son onglet.
    for (const tab of element.children) observer.observe(tab);
    element.addEventListener("scroll", measure, { passive: true });
    return () => {
      observer.disconnect();
      element.removeEventListener("scroll", measure);
    };
  }, [active, order]);
  const out = new Set(hidden.split("\n"));
  const concealed = list.filter((tab) => out.has(tab.key));

  const [dragged, setDragged] = useState<string>();
  const [over, setOver] = useState<string>();
  const draggedAt = list.findIndex((tab) => tab.key === dragged);
  /** Un onglet ne quitte pas son groupe (épinglés ou non). */
  const accepts = (tab: Tab) =>
    draggedAt >= 0 && tab.key !== dragged && tab.pinned === list[draggedAt]!.pinned;

  const focusActive = () =>
    requestAnimationFrame(() => document.getElementById(tabId(tabs.active() ?? ""))?.focus());
  const onKeyDown = (e: KeyboardEvent) => {
    const index = list.findIndex((tab) => tab.key === active);
    const target = {
      ArrowRight: list[(index + 1) % list.length],
      ArrowLeft: list[(index - 1 + list.length) % list.length],
      Home: list[0],
      End: list.at(-1),
    }[e.key];
    if (e.key === "Delete" && active) tabs.close(active);
    else if (target) tabs.activate(target.key);
    else return;
    e.preventDefault();
    focusActive();
  };

  return (
    <div className="flex h-9 shrink-0 items-center gap-1 border-b border-border">
      <div
        ref={strip}
        role="tablist"
        aria-label={t("tabs-label")}
        className="flex h-full min-w-0 overflow-x-auto [scrollbar-width:none]"
        onKeyDown={onKeyDown}
      >
        {list.map((tab, index) => {
          const selected = tab.key === active;
          const closable = (from: number, to?: number) =>
            list.slice(from, to).some((one) => !one.pinned && one.key !== tab.key);
          const menu = (
            <>
              <ContextMenuItem onSelect={() => tabs.close(tab.key)}>
                {t("action-tab-close")}
              </ContextMenuItem>
              <ContextMenuItem disabled={!closable(0)} onSelect={() => tabs.closeOthers(tab.key)}>
                {t("action-tab-close-others")}
              </ContextMenuItem>
              <ContextMenuItem
                disabled={!closable(0, index)}
                onSelect={() => tabs.closeSide(tab.key, "left")}
              >
                {t("tab-close-left")}
              </ContextMenuItem>
              <ContextMenuItem
                disabled={!closable(index)}
                onSelect={() => tabs.closeSide(tab.key, "right")}
              >
                {t("tab-close-right")}
              </ContextMenuItem>
              <ContextMenuItem
                disabled={list.every((one) => one.pinned)}
                onSelect={() => tabs.closeAll()}
              >
                {t("tab-close-all")}
              </ContextMenuItem>
              <ContextMenuSeparator />
              <ContextMenuItem onSelect={() => tabs.togglePin(tab.key)}>
                {t(tab.pinned ? "tab-unpin" : "tab-pin")}
              </ContextMenuItem>
              {movable && (
                <>
                  <ContextMenuItem
                    disabled={list[index - 1]?.pinned !== tab.pinned}
                    onSelect={() => tabs.shift(tab.key, -1)}
                  >
                    {t("tab-move-left")}
                  </ContextMenuItem>
                  <ContextMenuItem
                    disabled={list[index + 1]?.pinned !== tab.pinned}
                    onSelect={() => tabs.shift(tab.key, 1)}
                  >
                    {t("tab-move-right")}
                  </ContextMenuItem>
                </>
              )}
              <ContextMenuItem onSelect={() => tabs.reopen()}>
                {t("action-tab-reopen")}
              </ContextMenuItem>
            </>
          );
          return (
            <ContextMenu key={tab.key} items={menu}>
              <button
                type="button"
                role="tab"
                id={tabId(tab.key)}
                aria-selected={selected}
                aria-controls={selected ? panelId(tab.key) : undefined}
                tabIndex={selected ? 0 : -1}
                data-tab={tab.key}
                draggable={movable}
                onDragStart={(e) => {
                  e.dataTransfer.effectAllowed = "move";
                  e.dataTransfer.setData(TAB_MIME, tab.key);
                  setDragged(tab.key);
                }}
                onDragEnd={() => {
                  setDragged(undefined);
                  setOver(undefined);
                }}
                onDragOver={(e) => {
                  if (!accepts(tab)) return;
                  e.preventDefault();
                  setOver(tab.key);
                }}
                onDragLeave={() => setOver((key) => (key === tab.key ? undefined : key))}
                onDrop={(e) => {
                  if (!accepts(tab)) return;
                  e.preventDefault();
                  tabs.move(dragged!, tab.key);
                  setOver(undefined);
                }}
                className={cn(
                  "uf-anim-appear group flex h-full max-w-56 min-w-24 shrink-0 cursor-pointer items-center gap-2 border-t-2 border-r border-t-transparent border-r-border pr-1.5 pl-2.5",
                  selected ? "border-t-accent" : "text-fg-muted hover:bg-bg-hover hover:text-fg",
                  tab.key === dragged && "opacity-50",
                  // Repère du dépôt : du côté où l'onglet s'insère.
                  tab.key === over &&
                    (index < draggedAt
                      ? "shadow-[inset_3px_0_0_var(--uf-color-accent)]"
                      : "shadow-[inset_-3px_0_0_var(--uf-color-accent)]"),
                )}
                onClick={() => tabs.activate(tab.key)}
                onDoubleClick={() => tabs.keep(tab.key)}
                onAuxClick={(e) => e.button === 1 && tabs.close(tab.key)}
              >
                {marker(tab)}
                <span className={cn("flex-1 truncate text-left", tab.preview && "italic")}>
                  {title(tab)}
                </span>
                {tab.pinned && (
                  <Icon name="action.pin" label={t("tab-pinned")} className="size-3" />
                )}
                {tab.preview && <span className="sr-only">{t("tab-preview")}</span>}
                {/* Fermeture à la souris ; au clavier : Suppr ou Ctrl+W. */}
                <span
                  aria-hidden="true"
                  className={cn(
                    "rounded-sm p-0.5 hover:bg-bg-hover",
                    !selected && "opacity-0 group-hover:opacity-100",
                  )}
                  onClick={(e) => {
                    e.stopPropagation();
                    tabs.close(tab.key);
                  }}
                >
                  <Icon name="action.close" className="size-3.5" />
                </span>
              </button>
            </ContextMenu>
          );
        })}
      </div>
      {concealed.length > 0 ? (
        <HiddenTabs
          tabs={concealed}
          title={title}
          detail={detail}
          marker={marker}
          onNew={onNew}
          onOpen={(key) => {
            tabs.activate(key);
            focusActive();
          }}
          onCloseTab={tabs.close}
        />
      ) : (
        <Button
          variant="ghost"
          size="icon"
          aria-label={t("action-tab-new")}
          title={t("action-tab-new")}
          onClick={onNew}
        >
          <Icon name="action.new" />
        </Button>
      )}
    </div>
  );
}
