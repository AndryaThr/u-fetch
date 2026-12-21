import { createVirtualizer } from "@tanstack/solid-virtual";
import { createMemo, createSignal, For, Index, onMount, Show } from "solid-js";
import type { CoreError, EntryKind, IndexEntry } from "../bindings";
import { useApp } from "../context";
import { Icon, type IconName } from "../icons";
import { Illustration } from "../illustrations";
import { Dialog } from "../shell/Dialog";
import { visibleRows, type Row } from "./store";

/** Position « à la fin » pour `itemMove`. */
const END = 2 ** 32 - 1;

interface Menu {
  /** Élément visé ; `null` : la racine (clic dans le vide). */
  entry: IndexEntry | null;
  x: number;
  y: number;
}

/** Éléments qui s'ouvrent dans l'éditeur de requête. */
const isRequestKind = (kind: EntryKind) =>
  kind === "request" || kind === "soap" || kind === "graphql";

const iconOf = (row: Row, open: boolean): IconName => {
  switch (row.entry.kind) {
    case "folder":
      return open ? "tree.folder-open" : "tree.folder";
    case "example":
      return "tree.example";
    case "soap":
      return "protocol.soap";
    case "graphql":
      return "protocol.graphql";
    default:
      return "protocol.http";
  }
};

/**
 * Arbre virtualisé d'une collection : clavier (flèches, Entrée, F2, Suppr,
 * Alt+flèches pour déplacer, Maj+F10 pour le menu), glisser-déposer et menu
 * contextuel. Les opérations passent par le cœur ; l'arbre revient par l'abonnement.
 */
export function Tree(props: {
  collectionId: string;
  name: string;
  onSearch(): void;
  onOpenRequest(entry: IndexEntry): void;
}) {
  const { i18n, transport, trees, settings } = useApp();
  const { t } = i18n;
  const tree = trees.get(props.collectionId);
  const [expanded, setExpanded] = createSignal<ReadonlySet<string>>(new Set());
  const [active, setActive] = createSignal<string>();
  const [renaming, setRenaming] = createSignal<string>();
  const [menu, setMenu] = createSignal<Menu>();
  const [confirm, setConfirm] = createSignal<IndexEntry>();
  const [error, setError] = createSignal<CoreError>();
  const [dragged, setDragged] = createSignal<IndexEntry>();
  const rows = createMemo(() => visibleRows(tree.entries(), expanded()));
  const domId = `uf-tree-${props.collectionId}`;
  const rowId = (index: number) => `${domId}-${index}`;
  let scroller: HTMLDivElement | undefined;
  let container: HTMLDivElement | undefined;

  const virtualizer = createVirtualizer({
    get count() {
      return rows().length;
    },
    getScrollElement: () => scroller ?? null,
    estimateSize: () => 28,
    overscan: 12,
  });

  const activeIndex = () => rows().findIndex((r) => r.entry.path === active());
  const byPath = (path: string | null | undefined) =>
    path ? tree.entries().find((e) => e.path === path) : undefined;
  const siblingsOf = (parent: string | null) =>
    tree.entries().filter((e) => (e.parent ?? null) === parent);

  const run = (action: () => Promise<unknown>) => {
    setError(undefined);
    action().catch((e: CoreError) => setError(e));
  };
  const focusTree = () => container?.focus();
  const select = (index: number) => {
    const row = rows()[index];
    if (!row) return;
    setActive(row.entry.path);
    virtualizer.scrollToIndex(index);
  };
  const setOpen = (path: string, open: boolean) =>
    setExpanded((set) => {
      const next = new Set(set);
      if (open) next.add(path);
      else next.delete(path);
      return next;
    });

  // Dossier où créer : le dossier actif, le parent de l'élément actif, ou la racine.
  const targetFolder = (entry: IndexEntry | null | undefined): string | null => {
    if (!entry) return null;
    if (entry.kind === "folder") return entry.path;
    return byPath(entry.parent)?.kind === "folder" ? (entry.parent ?? null) : null;
  };
  const create = (kind: EntryKind, parent: string | null) =>
    run(async () => {
      const name = t(
        kind === "folder"
          ? "tree-new-folder-name"
          : kind === "graphql"
            ? "tree-new-graphql-name"
            : "tree-new-request-name",
      );
      const path = await transport.itemCreate(props.collectionId, kind, parent, name);
      if (parent) setOpen(parent, true);
      setActive(path);
      setRenaming(path);
    });
  const commitRename = (entry: IndexEntry, name: string) => {
    setRenaming(undefined);
    const trimmed = name.trim();
    if (!trimmed || trimmed === entry.name) return focusTree();
    run(async () => {
      setActive(await transport.itemRename(props.collectionId, entry.path, trimmed));
      focusTree();
    });
  };
  const duplicate = (entry: IndexEntry) =>
    run(async () => {
      const name = t("tree-copy-name", { name: entry.name });
      setActive(await transport.itemDuplicate(props.collectionId, entry.path, name));
    });
  const remove = (entry: IndexEntry) => {
    if (settings.get<boolean>("general.confirmations.deleteItem") === false) {
      run(() => transport.itemDelete(props.collectionId, entry.path));
    } else setConfirm(entry);
  };
  const move = (entry: IndexEntry, parent: string | null, position: number) =>
    run(async () => {
      const path = await transport.itemMove(props.collectionId, entry.path, parent, position);
      if (parent) setOpen(parent, true);
      setActive(path);
    });
  // `true` si `path` est `ancestor` ou l'un de ses descendants.
  const within = (path: string | null | undefined, ancestor: IndexEntry): boolean => {
    for (let p = path; p; p = byPath(p)?.parent) if (p === ancestor.path) return true;
    return false;
  };
  const drop = (target: IndexEntry) => {
    const source = dragged();
    setDragged(undefined);
    if (!source || within(target.path, source)) return;
    if (target.kind === "folder") return move(source, target.path, END);
    const parent = target.parent ?? null;
    const position = siblingsOf(parent)
      .filter((e) => e.path !== source.path)
      .findIndex((e) => e.path === target.path);
    move(source, parent, position);
  };
  const shift = (entry: IndexEntry, delta: number) => {
    const parent = entry.parent ?? null;
    const index = siblingsOf(parent).findIndex((e) => e.path === entry.path);
    const to = index + delta;
    if (to === Math.min(Math.max(to, 0), siblingsOf(parent).length - 1)) move(entry, parent, to);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (renaming()) return;
    const index = Math.max(activeIndex(), 0);
    const row = rows()[index];
    if (!row) return;
    const entry = row.entry;
    const open = expanded().has(entry.path);
    if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      shift(entry, e.key === "ArrowUp" ? -1 : 1);
    } else if (e.key === "ArrowDown") select(index + 1);
    else if (e.key === "ArrowUp") select(index - 1);
    else if (e.key === "Home") select(0);
    else if (e.key === "End") select(rows().length - 1);
    else if (e.key === "ArrowRight") {
      if (row.hasChildren && !open) setOpen(entry.path, true);
      else if (row.hasChildren) select(index + 1);
    } else if (e.key === "ArrowLeft") {
      if (open) setOpen(entry.path, false);
      else select(rows().findIndex((r) => r.entry.path === entry.parent));
    } else if (e.key === "Enter") {
      if (row.hasChildren) setOpen(entry.path, !open);
      else if (isRequestKind(entry.kind)) props.onOpenRequest(entry);
    } else if (e.key === "F2") setRenaming(entry.path);
    else if (e.key === "Delete") remove(entry);
    else if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
      const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
      setMenu({ entry, x: rect.left + 16, y: rect.top + 16 });
    } else return;
    e.preventDefault();
  };

  return (
    <div class="uf-tree" data-zone="ui">
      <div class="uf-tree-header">
        <h2 class="uf-tree-title" title={props.name}>
          {props.name}
        </h2>
        <button
          type="button"
          class="uf-icon-button"
          aria-label={t("tree-new-request")}
          title={t("tree-new-request")}
          onClick={() => create("request", targetFolder(byPath(active())))}
        >
          <Icon name="action.new" />
        </button>
        <button
          type="button"
          class="uf-icon-button"
          aria-label={t("tree-new-folder")}
          title={t("tree-new-folder")}
          onClick={() => create("folder", targetFolder(byPath(active())))}
        >
          <Icon name="tree.new-folder" />
        </button>
        <button
          type="button"
          class="uf-icon-button"
          aria-label={t("action-search-open")}
          title={t("action-search-open")}
          onClick={() => props.onSearch()}
        >
          <Icon name="action.search" />
        </button>
      </div>
      <Show when={error() ?? tree.error()}>
        {(e) => (
          <p class="uf-error" role="alert">
            {i18n.error(e())}
          </p>
        )}
      </Show>
      <Show when={tree.loaded() && rows().length === 0}>
        <div class="uf-empty">
          <Illustration name="empty-collection" />
          <p class="uf-muted">{t("tree-empty")}</p>
        </div>
      </Show>
      {/* Toujours monté : le virtualiseur garde la référence de son conteneur. */}
      <div ref={(el) => (scroller = el)} class="uf-tree-scroll">
        <div
          ref={(el) => (container = el)}
          role="tree"
          tabindex="0"
          aria-label={t("tree-label", { name: props.name })}
          aria-activedescendant={activeIndex() >= 0 ? rowId(activeIndex()) : undefined}
          class="uf-tree-rows"
          style={{ height: `${virtualizer.getTotalSize()}px` }}
          onFocus={() => {
            if (!active() && rows()[0]) setActive(rows()[0]!.entry.path);
          }}
          onKeyDown={onKeyDown}
          onContextMenu={(e) => {
            if (e.target !== e.currentTarget) return;
            e.preventDefault();
            setMenu({ entry: null, x: e.clientX, y: e.clientY });
          }}
        >
          <Index each={virtualizer.getVirtualItems()}>
            {(item) => {
              const row = () => rows()[item().index]!;
              const open = () => expanded().has(row().entry.path);
              return (
                <Show when={rows()[item().index]}>
                  <div
                    id={rowId(item().index)}
                    role="treeitem"
                    aria-level={row().depth + 1}
                    aria-posinset={row().position}
                    aria-setsize={row().siblings}
                    aria-expanded={row().hasChildren ? open() : undefined}
                    aria-selected={row().entry.path === active()}
                    class="uf-tree-row"
                    classList={{ "uf-dragging": dragged()?.path === row().entry.path }}
                    data-index={item().index}
                    ref={(el) => queueMicrotask(() => virtualizer.measureElement(el))}
                    style={{
                      transform: `translateY(${item().start}px)`,
                      "padding-inline-start": `calc(${row().depth} * var(--uf-space-4) + var(--uf-space-2))`,
                    }}
                    draggable={row().entry.kind !== "example"}
                    onClick={() => {
                      setActive(row().entry.path);
                      if (row().hasChildren) setOpen(row().entry.path, !open());
                      focusTree();
                    }}
                    onDblClick={() => {
                      const entry = row().entry;
                      if (isRequestKind(entry.kind)) {
                        props.onOpenRequest(entry);
                      }
                    }}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      setActive(row().entry.path);
                      setMenu({ entry: row().entry, x: e.clientX, y: e.clientY });
                    }}
                    onDragStart={(e) => {
                      setDragged(row().entry);
                      e.dataTransfer?.setData("text/plain", row().entry.name);
                    }}
                    onDragEnd={() => setDragged(undefined)}
                    onDragOver={(e) => e.preventDefault()}
                    onDrop={(e) => {
                      e.preventDefault();
                      drop(row().entry);
                    }}
                  >
                    <span class="uf-tree-twisty">
                      <Show when={row().hasChildren}>
                        <Icon name={open() ? "tree.collapse" : "tree.expand"} />
                      </Show>
                    </span>
                    <Icon name={iconOf(row(), open())} />
                    <Show when={row().entry.method}>
                      {(method) => (
                        <span
                          class="uf-method"
                          style={{
                            color: `var(--uf-color-method-${method().toLowerCase()}, var(--uf-color-fg-muted))`,
                          }}
                        >
                          {method()}{" "}
                        </span>
                      )}
                    </Show>
                    <Show
                      when={renaming() === row().entry.path}
                      fallback={<span class="uf-tree-name">{row().entry.name}</span>}
                    >
                      <input
                        class="uf-tree-rename"
                        aria-label={t("tree-rename")}
                        value={row().entry.name}
                        ref={(el) =>
                          onMount(() => {
                            el.focus();
                            el.select();
                          })
                        }
                        onClick={(e) => e.stopPropagation()}
                        onKeyDown={(e) => {
                          e.stopPropagation();
                          if (e.key === "Enter") commitRename(row().entry, e.currentTarget.value);
                          if (e.key === "Escape") {
                            setRenaming(undefined);
                            focusTree();
                          }
                        }}
                        onBlur={(e) => {
                          if (renaming() === row().entry.path) {
                            commitRename(row().entry, e.currentTarget.value);
                          }
                        }}
                      />
                    </Show>
                  </div>
                </Show>
              );
            }}
          </Index>
        </div>
      </div>
      <Show when={tree.issues().length > 0}>
        <details class="uf-tree-issues">
          <summary class="uf-warning">{t("tree-issues", { count: tree.issues().length })}</summary>
          <ul>
            <For each={tree.issues()}>
              {(issue) => (
                <li>
                  <code>{issue.path}</code> {i18n.error(issue.error)}
                </li>
              )}
            </For>
          </ul>
        </details>
      </Show>
      <Show when={menu()} keyed>
        {(m) => (
          <ContextMenu
            menu={m}
            onClose={() => {
              setMenu(undefined);
              focusTree();
            }}
            onNew={(kind) => create(kind, targetFolder(m.entry))}
            onRename={(entry) => setRenaming(entry.path)}
            onDuplicate={duplicate}
            onDelete={remove}
          />
        )}
      </Show>
      <Show when={confirm()} keyed>
        {(entry) => (
          <Dialog
            title={t("tree-delete-title", { name: entry.name })}
            onClose={() => setConfirm(undefined)}
          >
            <p>{t(entry.kind === "folder" ? "tree-delete-folder" : "tree-delete-item")}</p>
            <div class="uf-dialog-actions">
              <button type="button" onClick={() => setConfirm(undefined)}>
                {t("collection-cancel")}
              </button>
              <button
                type="button"
                class="uf-danger"
                onClick={() => {
                  setConfirm(undefined);
                  run(() => transport.itemDelete(props.collectionId, entry.path));
                  focusTree();
                }}
              >
                {t("tree-delete")}
              </button>
            </div>
          </Dialog>
        )}
      </Show>
    </div>
  );
}

/** Menu contextuel de l'arbre : flèches, Entrée, Échap. */
function ContextMenu(props: {
  menu: Menu;
  onClose(): void;
  onNew(kind: EntryKind): void;
  onRename(entry: IndexEntry): void;
  onDuplicate(entry: IndexEntry): void;
  onDelete(entry: IndexEntry): void;
}) {
  const { t } = useApp().i18n;
  let box: HTMLDivElement | undefined;
  const entry = props.menu.entry;
  const items: { label: string; icon: IconName; run(): void }[] = [
    { label: t("tree-new-request"), icon: "action.new", run: () => props.onNew("request") },
    {
      label: t("tree-new-graphql"),
      icon: "protocol.graphql",
      run: () => props.onNew("graphql"),
    },
    { label: t("tree-new-folder"), icon: "tree.new-folder", run: () => props.onNew("folder") },
    ...(entry
      ? [
          {
            label: t("tree-rename"),
            icon: "action.edit" as const,
            run: () => props.onRename(entry),
          },
          ...(entry.kind === "example"
            ? []
            : [
                {
                  label: t("tree-duplicate"),
                  icon: "action.duplicate" as const,
                  run: () => props.onDuplicate(entry),
                },
              ]),
          {
            label: t("tree-delete"),
            icon: "action.delete" as const,
            run: () => props.onDelete(entry),
          },
        ]
      : []),
  ];
  const buttons = () => Array.from(box?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? []);
  onMount(() => buttons()[0]?.focus());
  const onKeyDown = (e: KeyboardEvent) => {
    const list = buttons();
    const index = list.indexOf(document.activeElement as HTMLElement);
    if (e.key === "Escape" || e.key === "Tab") props.onClose();
    else if (e.key === "ArrowDown") list[(index + 1) % list.length]?.focus();
    else if (e.key === "ArrowUp") list[(index - 1 + list.length) % list.length]?.focus();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  return (
    <div
      class="uf-menu-backdrop"
      onMouseDown={(e) => e.target === e.currentTarget && props.onClose()}
    >
      <div
        ref={(el) => (box = el)}
        role="menu"
        aria-label={entry ? entry.name : t("tree-root")}
        class="uf-menu"
        style={{ left: `${props.menu.x}px`, top: `${props.menu.y}px` }}
        onKeyDown={onKeyDown}
      >
        <For each={items}>
          {(item) => (
            <button
              type="button"
              role="menuitem"
              tabindex="-1"
              onClick={() => {
                props.onClose();
                item.run();
              }}
            >
              <Icon name={item.icon} /> {item.label}
            </button>
          )}
        </For>
      </div>
    </div>
  );
}
