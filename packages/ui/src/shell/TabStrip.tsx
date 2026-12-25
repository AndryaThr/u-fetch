import { useEffect, useRef, type KeyboardEvent, type ReactNode } from "react";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { ContextMenu, ContextMenuItem, ContextMenuSeparator } from "../ui/context-menu";
import type { Tab, Tabs } from "./tabs";

export const tabId = (key: string) => `uf-tab-${key}`;
export const panelId = (key: string) => `uf-panel-${key}`;

/**
 * Onglets ouverts (motif ARIA `tablist`, activation automatique) : flèches,
 * Début/Fin pour se déplacer, Suppr pour fermer, double-clic pour garder un
 * aperçu, clic du milieu pour fermer, clic droit pour en fermer plusieurs.
 */
export function TabStrip({
  tabs,
  title,
  marker,
  onNew,
}: {
  tabs: Tabs;
  title(tab: Tab): string;
  /** Repère à gauche du titre : icône ou méthode HTTP. */
  marker(tab: Tab): ReactNode;
  onNew(): void;
}) {
  const { t } = useApp().i18n;
  const list = useSignal(tabs.tabs);
  const active = useSignal(tabs.active);

  // `Ctrl+Tab`, la palette ou une fenêtre rétrécie : l'onglet actif peut être hors
  // de la bande visible. L'observateur se déclenche aussi une fois au départ.
  const strip = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const observer = new ResizeObserver(() =>
      document
        .getElementById(tabId(active ?? ""))
        ?.scrollIntoView?.({ block: "nearest", inline: "nearest" }),
    );
    if (strip.current) observer.observe(strip.current);
    return () => observer.disconnect();
  }, [active]);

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
                className={cn(
                  "group flex h-full max-w-56 min-w-24 cursor-pointer items-center gap-2 border-t-2 border-r border-t-transparent border-r-border pr-1.5 pl-2.5",
                  selected ? "border-t-accent" : "text-fg-muted hover:bg-bg-hover hover:text-fg",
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
      <Button
        variant="ghost"
        size="icon"
        aria-label={t("action-tab-new")}
        title={t("action-tab-new")}
        onClick={onNew}
      >
        <Icon name="action.new" />
      </Button>
    </div>
  );
}
