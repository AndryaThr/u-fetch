import * as Popover from "@radix-ui/react-popover";
import { useState, type ReactNode } from "react";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { Input } from "../ui/field";
import type { Tab } from "./tabs";

/** Au-delà, un filtre aide à trouver l'onglet. */
const MANY = 8;

/** Onglets hors de la bande visible : les ouvrir, les fermer, ou en créer un. */
export function HiddenTabs({
  tabs,
  title,
  detail,
  marker,
  onNew,
  onOpen,
  onCloseTab,
}: {
  tabs: readonly Tab[];
  title(tab: Tab): string;
  /** Collection de l'onglet. */
  detail(tab: Tab): string | undefined;
  marker(tab: Tab): ReactNode;
  onNew(): void;
  onOpen(key: string): void;
  onCloseTab(key: string): void;
}) {
  const { t } = useApp().i18n;
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const wanted = query.trim().toLowerCase();
  const shown = tabs.filter((tab) =>
    `${title(tab)} ${detail(tab) ?? ""}`.toLowerCase().includes(wanted),
  );
  const label = t("tabs-hidden", { count: tabs.length });
  const act = (run: () => void) => () => {
    setOpen(false);
    run();
  };
  return (
    <Popover.Root
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        setQuery("");
      }}
    >
      <Popover.Trigger asChild>
        <Button variant="ghost" className="h-7 gap-1 px-1.5" aria-label={label} title={label}>
          <Icon name="action.list" />
          {tabs.length}
        </Button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          data-zone="ui"
          align="end"
          sideOffset={4}
          aria-label={label}
          className="uf-anim-drop z-50 flex max-h-[60vh] w-80 flex-col gap-1 rounded-md border border-border bg-bg-raised p-1 text-fg shadow-raised"
        >
          <Button variant="ghost" className="justify-start px-2 text-fg" onClick={act(onNew)}>
            <Icon name="action.new" />
            {t("action-tab-new")}
          </Button>
          {tabs.length > MANY && (
            <Input
              type="search"
              aria-label={t("tabs-filter")}
              placeholder={t("tabs-filter")}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          )}
          <ul className="min-h-0 overflow-auto border-t border-border pt-1">
            {shown.map((tab) => (
              <li key={tab.key} className="flex items-center rounded-sm hover:bg-bg-hover">
                <button
                  type="button"
                  className="flex h-row min-w-0 flex-1 cursor-pointer items-center gap-2 px-2 text-left"
                  onClick={act(() => onOpen(tab.key))}
                >
                  {marker(tab)}
                  <span className="truncate">{title(tab)}</span>
                  <span className="ml-auto truncate pl-2 text-fg-muted">{detail(tab)}</span>
                </button>
                <Button
                  variant="ghost"
                  size="icon"
                  className="size-6"
                  aria-label={t("tab-close-named", { name: title(tab) })}
                  onClick={() => onCloseTab(tab.key)}
                >
                  <Icon name="action.close" className="size-3.5" />
                </Button>
              </li>
            ))}
          </ul>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
