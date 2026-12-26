import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useEffectEvent, useRef, useState, type KeyboardEvent } from "react";
import type { CollectionInfo, CoreError, EntryKind, IndexEntry } from "../bindings";
import { ItemHistoryDialog } from "../advanced";
import { useApp } from "../context";
import { isEssential, useEssential } from "../essential";
import { Icon, icons, type IconName } from "../icons";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { Pane, PaneHeader, PaneTitle } from "../ui/pane";
import { cn } from "../ui/cn";
import { Dialog, DialogActions } from "../ui/dialog";
import { Empty } from "../ui/empty";
import { Input } from "../ui/field";
import { Menu, MenuItem } from "../ui/menu";
import { Method } from "../ui/method";
import { visibleRows, type Row } from "./store";
import { ErrorText } from "../ui/notice";

/** Position « à la fin » pour `itemMove`. */
const END = 2 ** 32 - 1;

/** Requêtes que l'arbre sait créer, dans l'ordre du menu. */
const CREATED = [
  "request",
  "graphql",
  "soap",
  "ws",
  "sse",
  "sio",
  "grpc",
  "mqtt",
  "llm",
  "mcp",
] as const;
const REQUEST_KINDS: readonly EntryKind[] = CREATED;

/** Éléments qui s'ouvrent dans l'éditeur de requête. */
export const isRequestKind = (kind: EntryKind) => REQUEST_KINDS.includes(kind);

/** Données d'un glisser-déposer : identifiant de la requête prise dans l'arbre. */
export const REQUEST_MIME = "application/x-ufetch-request";

/** Carte latérale : l'arbre de la collection courante, sinon la liste des collections. */
export function TreePane({
  collection,
  openedId,
  onOpenCollection,
  onOpenItem,
}: {
  collection?: CollectionInfo;
  /** Requête de l'onglet actif, montrée dans l'arbre. */
  openedId?: string;
  onOpenCollection(collection: CollectionInfo): void;
  onOpenItem(collectionId: string, entry: IndexEntry): void;
}) {
  const { i18n, collections } = useApp();
  const { t } = i18n;
  const list = useSignal(collections.list).filter((c) => !c.archived && !c.missing);

  if (collection) {
    return (
      <Tree
        collection={collection}
        openedId={openedId}
        onOpenItem={(entry) => onOpenItem(collection.id, entry)}
      />
    );
  }
  return (
    <Pane className="flex-1">
      <PaneHeader>
        <PaneTitle>{t("collections-title")}</PaneTitle>
      </PaneHeader>
      {list.length === 0 ? (
        <Empty illustration="no-collection" text={t("sidebar-empty")} />
      ) : (
        <ul className="min-h-0 flex-1 overflow-auto p-1.5">
          {list.map((c) => (
            <li key={c.id}>
              <button
                type="button"
                className="flex h-row w-full cursor-pointer items-center gap-2 rounded-md px-2 text-left hover:bg-bg-hover"
                onClick={() => onOpenCollection(c)}
              >
                <Icon name="collection.open" className="text-fg-muted" />
                <span className="truncate">{c.name}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </Pane>
  );
}

/** Lignes retenues par le filtre, avec leurs dossiers parents. */
function filtered(entries: readonly IndexEntry[], query: string): readonly IndexEntry[] {
  const wanted = query.trim().toLowerCase();
  if (!wanted) return entries;
  const byPath = new Map(entries.map((e) => [e.path, e]));
  const keep = new Set<string>();
  for (const entry of entries) {
    if (!`${entry.name} ${entry.url ?? ""}`.toLowerCase().includes(wanted)) continue;
    let node: IndexEntry | undefined = entry;
    while (node && !keep.has(node.path)) {
      keep.add(node.path);
      node = node.parent ? byPath.get(node.parent) : undefined;
    }
  }
  return entries.filter((e) => keep.has(e.path));
}

/** Les exemples suivent leur requête, les automatisations restent à la racine. */
const isMovable = (entry: IndexEntry) => entry.kind !== "example" && entry.kind !== "automation";

export const iconOf = (kind: EntryKind, open: boolean): IconName => {
  if (kind === "folder") return open ? "tree.folder-open" : "tree.folder";
  if (kind === "automation") return "app.automation";
  if (kind === "example") return "tree.example";
  const own = `protocol.${kind}`;
  return own in icons ? (own as IconName) : "protocol.http";
};

/**
 * Arbre virtualisé : flèches, Entrée, F2 pour renommer, Suppr, Maj+F10 pour le
 * menu. Les opérations passent par le cœur ; l'arbre revient par l'abonnement.
 */
function Tree({
  collection,
  openedId,
  onOpenItem,
}: {
  collection: CollectionInfo;
  openedId?: string;
  onOpenItem(entry: IndexEntry): void;
}) {
  const { i18n, transport, trees, settings, navigation } = useApp();
  const { t } = i18n;
  const essential = useEssential();
  const tree = trees.get(collection.id);
  const entries = useSignal(tree.entries);
  const issues = useSignal(tree.issues);
  const loaded = useSignal(tree.loaded);
  const loadError = useSignal(tree.error);
  const [query, setQuery] = useState("");
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const [active, setActive] = useState<string>();
  const [dragged, setDragged] = useState<IndexEntry>();
  const [renaming, setRenaming] = useState<string>();
  const [menu, setMenu] = useState<string>();
  const [confirm, setConfirm] = useState<IndexEntry>();
  const [versions, setVersions] = useState<IndexEntry>();
  const [error, setError] = useState<CoreError>();
  const container = useRef<HTMLDivElement>(null);
  // Action du menu qui prend le focus : attend que le menu l'ait rendu à l'arbre.
  const afterMenu = useRef<(() => void) | undefined>(undefined);

  // L'onglet actif a changé : sélectionner sa requête et déplier ses dossiers.
  const [shownId, setShownId] = useState<string>();
  const opened = entries.find((e) => e.id === openedId);
  if (opened && opened.id !== shownId) {
    setShownId(opened.id);
    setActive(opened.path);
    const byPath = new Map(entries.map((e) => [e.path, e]));
    const parents = new Set(expanded);
    for (let path = opened.parent; path; path = byPath.get(path)?.parent) parents.add(path);
    setExpanded(parents);
  }

  const kept = filtered(entries, query);
  // Pendant un filtre, tout est déplié : les résultats doivent être visibles.
  const open = query.trim() ? new Set(kept.map((e) => e.path)) : expanded;
  const rows = visibleRows(kept, open);
  const activeIndex = rows.findIndex((r) => r.entry.path === active);
  const compact = settings.get<string>("general.density") === "compact";
  const rowHeight = compact ? 24 : 28;
  // oxlint-disable-next-line react/incompatible-library -- React Compiler n'est pas utilisé.
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => container.current,
    estimateSize: () => rowHeight,
    overscan: 12,
  });
  useEffect(() => virtualizer.measure(), [virtualizer, rowHeight]);
  const showActive = useEffectEvent(() => {
    if (activeIndex >= 0) virtualizer.scrollToIndex(activeIndex);
  });
  useEffect(() => showActive(), [shownId]);

  const run = (action: () => Promise<unknown>) => {
    setError(undefined);
    action().catch((reason: CoreError) => setError(reason));
  };
  /** Dossier qu'on vient de déplier : ses lignes apparaissent en douceur. */
  const [unfolded, setUnfolded] = useState<string>();
  useEffect(() => {
    if (!unfolded) return;
    const timer = setTimeout(() => setUnfolded(undefined), 200);
    return () => clearTimeout(timer);
  }, [unfolded]);
  const setOpen = (path: string, value: boolean) => {
    setUnfolded(value ? path : undefined);
    setExpanded((set) => {
      const next = new Set(set);
      if (value) next.add(path);
      else next.delete(path);
      return next;
    });
  };
  const select = (index: number) => {
    const row = rows[index];
    if (!row) return;
    setActive(row.entry.path);
    virtualizer.scrollToIndex(index);
  };
  const activate = (row: Row) => {
    setActive(row.entry.path);
    if (row.entry.kind === "folder") setOpen(row.entry.path, !open.has(row.entry.path));
    else if (isRequestKind(row.entry.kind) || row.entry.kind === "automation")
      onOpenItem(row.entry);
  };
  const create = (
    kind: (typeof CREATED)[number] | "folder" | "automation",
    parent: string | null,
  ) =>
    run(async () => {
      const name = t(`tree-new-${kind}-name`);
      const path = await transport.itemCreate(collection.id, kind, parent, name);
      if (parent) setOpen(parent, true);
      setQuery("");
      setActive(path);
      setRenaming(path);
    });
  const rename = (entry: IndexEntry, name: string) => {
    setRenaming(undefined);
    container.current?.focus();
    const wanted = name.trim();
    if (!wanted || wanted === entry.name) return;
    run(async () => setActive(await transport.itemRename(collection.id, entry.path, wanted)));
  };
  const deleteItem = (entry: IndexEntry) =>
    run(async () => {
      await transport.itemDelete(collection.id, entry.path);
      // La sélection passe à l'élément suivant du même dossier, sinon au précédent, sinon au dossier.
      const list = siblings(entry.parent ?? null);
      const at = list.findIndex((e) => e.path === entry.path);
      setActive((list[at + 1] ?? list[at - 1])?.path ?? entry.parent ?? undefined);
    });
  const remove = (entry: IndexEntry) => {
    if (settings.get<boolean>("general.confirmations.deleteItem") === false) {
      deleteItem(entry);
    } else setConfirm(entry);
  };

  const siblings = (parent: string | null) => entries.filter((e) => (e.parent ?? null) === parent);
  /** `position` : rang parmi les frères, l'élément déplacé non compté. */
  const move = (entry: IndexEntry, parent: string | null, position: number) =>
    run(async () => {
      const path = await transport.itemMove(collection.id, entry.path, parent, position);
      if (parent) setOpen(parent, true);
      setActive(path);
    });
  const shift = (entry: IndexEntry, delta: 1 | -1) => {
    const list = siblings(entry.parent ?? null);
    const to = list.findIndex((e) => e.path === entry.path) + delta;
    if (list[to] && isMovable(entry)) move(entry, entry.parent ?? null, to);
  };
  /** Dépôt dans un dossier, avant une requête, ou (sans cible) à la fin de la racine. */
  const drop = (target?: IndexEntry) => {
    const source = dragged;
    setDragged(undefined);
    if (!source) return;
    if (!target) return move(source, null, END);
    // Un dossier ne peut pas aller dans lui-même.
    for (let path: string | null | undefined = target.path; path;) {
      if (path === source.path) return;
      path = entries.find((e) => e.path === path)?.parent;
    }
    if (target.kind === "folder") return move(source, target.path, END);
    const parent = target.parent ?? null;
    const list = siblings(parent).filter((e) => e.path !== source.path);
    move(
      source,
      parent,
      list.findIndex((e) => e.path === target.path),
    );
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.target !== container.current) return;
    const row = rows[activeIndex];
    const isFolder = row?.entry.kind === "folder";
    const isOpen = row ? open.has(row.entry.path) : false;
    if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      if (row) shift(row.entry, e.key === "ArrowUp" ? -1 : 1);
    } else if (e.key === "ArrowDown") select(Math.min(activeIndex + 1, rows.length - 1));
    else if (e.key === "ArrowUp") select(Math.max(activeIndex - 1, 0));
    else if (e.key === "Home") select(0);
    else if (e.key === "End") select(rows.length - 1);
    else if (!row) return;
    else if (e.key === "ArrowRight" && isFolder && !isOpen) setOpen(row.entry.path, true);
    else if (e.key === "ArrowRight" && isFolder) select(activeIndex + 1);
    else if (e.key === "ArrowLeft" && isFolder && isOpen) setOpen(row.entry.path, false);
    else if (e.key === "ArrowLeft")
      select(rows.findIndex((r) => r.entry.path === row.entry.parent));
    else if (e.key === "Enter" || e.key === " ") activate(row);
    else if (e.key === "F2") setRenaming(row.entry.path);
    else if (e.key === "Delete") remove(row.entry);
    else if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) setMenu(row.entry.path);
    else return;
    e.preventDefault();
  };

  const domId = `uf-tree-${collection.id}`;

  return (
    <Pane className="flex-1">
      <PaneHeader>
        <PaneTitle title={collection.path}>{collection.name}</PaneTitle>
        <Menu
          trigger={
            <Button
              variant="ghost"
              size="icon"
              aria-label={t("tree-new-request")}
              title={t("tree-new-request")}
            >
              <Icon name="action.new" />
            </Button>
          }
        >
          {CREATED.filter((kind) => !essential || isEssential(kind)).map((kind) => (
            <MenuItem key={kind} onSelect={() => create(kind, null)}>
              <Icon name={iconOf(kind, false)} />
              {t(`tree-new-${kind}`)}
            </MenuItem>
          ))}
          <MenuItem onSelect={() => create("folder", null)}>
            <Icon name="tree.new-folder" />
            {t("tree-new-folder")}
          </MenuItem>
          {!essential && (
            <MenuItem onSelect={() => create("automation", null)}>
              <Icon name="app.automation" />
              {t("tree-new-automation")}
            </MenuItem>
          )}
        </Menu>
      </PaneHeader>
      <div className="p-2 pb-1">
        <Input
          type="search"
          className="w-full"
          aria-label={t("tree-filter")}
          placeholder={t("tree-filter")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </div>
      <ErrorText error={[loadError, error]} className="px-3 py-1" />
      {issues.length > 0 && (
        <p
          className="px-3 py-1 text-warning"
          title={issues.map((issue) => `${issue.path} : ${i18n.error(issue.error)}`).join("\n")}
        >
          {t("tree-issues", { count: issues.length })}
        </p>
      )}
      {loaded && rows.length === 0 ? (
        <Empty
          illustration={entries.length ? "empty-search" : "empty-collection"}
          text={t(entries.length ? "search-empty" : "tree-empty")}
        />
      ) : (
        <div
          ref={container}
          role="tree"
          tabIndex={0}
          aria-label={t("tree-label", { name: collection.name })}
          aria-activedescendant={activeIndex >= 0 ? `${domId}-${activeIndex}` : undefined}
          className="min-h-0 flex-1 overflow-auto px-1.5 pb-1.5"
          onKeyDown={onKeyDown}
          onDragOver={(e) => dragged && e.preventDefault()}
          onDrop={(e) => {
            e.preventDefault();
            drop();
          }}
          onFocus={(e) => {
            if (e.target === e.currentTarget && activeIndex < 0) select(0);
          }}
        >
          <div
            role="presentation"
            className="relative"
            style={{ height: virtualizer.getTotalSize() }}
          >
            {virtualizer.getVirtualItems().map(({ index, start }) => {
              const row = rows[index];
              if (!row) return null;
              const { entry } = row;
              const isOpen = open.has(entry.path);
              return (
                <div
                  key={entry.path}
                  id={`${domId}-${index}`}
                  role="treeitem"
                  aria-level={row.depth + 1}
                  aria-posinset={row.position}
                  aria-setsize={row.siblings}
                  aria-expanded={entry.kind === "folder" ? isOpen : undefined}
                  aria-selected={index === activeIndex}
                  title={[entry.url ?? entry.name, entry.docs].filter(Boolean).join("\n")}
                  className={cn(
                    "group absolute inset-x-0 top-0 flex h-row cursor-pointer items-center gap-1.5 rounded-md pr-1 hover:bg-bg-hover",
                    // Pas au défilement : seulement le dossier qu'on vient d'ouvrir.
                    entry.parent && entry.parent === unfolded && "uf-anim-appear",
                    index === activeIndex && "bg-bg-selected hover:bg-bg-selected",
                    dragged && "hover:outline-1 hover:outline-accent",
                    dragged?.path === entry.path && "opacity-50",
                  )}
                  style={{
                    transform: `translateY(${start}px)`,
                    paddingLeft: 6 + row.depth * 14,
                  }}
                  draggable={isMovable(entry) && renaming !== entry.path}
                  onDragStart={(e) => {
                    setDragged(entry);
                    e.dataTransfer.effectAllowed = "copyMove";
                    if (isRequestKind(entry.kind)) e.dataTransfer.setData(REQUEST_MIME, entry.id);
                    e.dataTransfer.setData("text/plain", entry.name);
                  }}
                  onDragEnd={() => setDragged(undefined)}
                  onDrop={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    drop(entry);
                  }}
                  onClick={() => activate(row)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setActive(entry.path);
                    setMenu(entry.path);
                  }}
                >
                  {entry.kind === "folder" ? (
                    <Icon
                      name="tree.expand"
                      className={cn("uf-anim-turn size-3.5 text-fg-muted", isOpen && "rotate-90")}
                    />
                  ) : (
                    <span className="w-3.5" />
                  )}
                  {entry.kind === "request" && entry.method ? (
                    <Method method={entry.method} />
                  ) : (
                    <Icon name={iconOf(entry.kind, isOpen)} className="text-fg-muted" />
                  )}
                  {renaming === entry.path ? (
                    <input
                      autoFocus
                      aria-label={t("tree-rename")}
                      className="h-5 min-w-0 flex-1 rounded-sm border border-focus bg-bg px-1"
                      defaultValue={entry.name}
                      onFocus={(e) => e.target.select()}
                      onClick={(e) => e.stopPropagation()}
                      onBlur={(e) => rename(entry, e.target.value)}
                      onKeyDown={(e) => {
                        e.stopPropagation();
                        if (e.key === "Escape") e.currentTarget.value = entry.name;
                        if (e.key === "Enter" || e.key === "Escape") e.currentTarget.blur();
                      }}
                    />
                  ) : (
                    <span className="flex-1 truncate">{entry.name}</span>
                  )}
                  {essential && !isEssential(entry.kind) && (
                    <span className="shrink-0 rounded-full border border-border px-1.5 text-[0.85em] text-fg-muted">
                      {t("desktop-only")}
                    </span>
                  )}
                  <span onClick={(e) => e.stopPropagation()}>
                    <Menu
                      open={menu === entry.path}
                      onOpenChange={(value) => setMenu(value ? entry.path : undefined)}
                      returnFocus={() => {
                        container.current?.focus();
                        afterMenu.current?.();
                        afterMenu.current = undefined;
                      }}
                      trigger={
                        <button
                          type="button"
                          tabIndex={-1}
                          aria-label={entry.name}
                          className="flex size-5 cursor-pointer items-center justify-center rounded-sm text-fg-muted opacity-0 group-hover:opacity-100 hover:text-fg data-[state=open]:opacity-100"
                        >
                          <Icon name="action.more" className="size-3.5" />
                        </button>
                      }
                    >
                      {entry.kind === "folder" && (
                        <>
                          <MenuItem onSelect={() => create("request", entry.path)}>
                            <Icon name="action.new" />
                            {t("tree-new-request")}
                          </MenuItem>
                          <MenuItem onSelect={() => create("folder", entry.path)}>
                            <Icon name="tree.new-folder" />
                            {t("tree-new-folder")}
                          </MenuItem>
                        </>
                      )}
                      <MenuItem
                        onSelect={() => (afterMenu.current = () => setRenaming(entry.path))}
                      >
                        <Icon name="action.edit" />
                        {t("tree-rename")}
                      </MenuItem>
                      <MenuItem onSelect={() => navigation.inspect(collection.id, entry.id)}>
                        <Icon name="app.panel" />
                        {t("panel-inspect")}
                      </MenuItem>
                      <MenuItem
                        onSelect={() =>
                          run(() =>
                            transport.itemDuplicate(
                              collection.id,
                              entry.path,
                              t("tree-copy-name", { name: entry.name }),
                            ),
                          )
                        }
                      >
                        <Icon name="action.duplicate" />
                        {t("tree-duplicate")}
                      </MenuItem>
                      {!essential && (
                        <MenuItem onSelect={() => (afterMenu.current = () => setVersions(entry))}>
                          <Icon name="app.history" />
                          {t("git-item-history")}
                        </MenuItem>
                      )}
                      <MenuItem
                        className="text-danger"
                        onSelect={() => (afterMenu.current = () => remove(entry))}
                      >
                        <Icon name="action.delete" />
                        {t("tree-delete")}
                      </MenuItem>
                    </Menu>
                  </span>
                </div>
              );
            })}
          </div>
        </div>
      )}
      {versions && (
        <ItemHistoryDialog
          collectionId={collection.id}
          entry={versions}
          onClose={() => setVersions(undefined)}
        />
      )}
      {confirm && (
        <Dialog
          title={t("tree-delete-title", { name: confirm.name })}
          onClose={() => setConfirm(undefined)}
        >
          <p>{t(confirm.kind === "folder" ? "tree-delete-folder" : "tree-delete-item")}</p>
          <DialogActions>
            <Button onClick={() => setConfirm(undefined)}>{t("collection-cancel")}</Button>
            <Button
              variant="danger"
              onClick={() => {
                setConfirm(undefined);
                deleteItem(confirm);
              }}
            >
              {t("tree-delete")}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </Pane>
  );
}
