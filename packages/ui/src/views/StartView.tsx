import { useId, useRef, useState, type KeyboardEvent } from "react";
import type { Added, CollectionInfo, CoreError } from "../bindings";
import { CloneDialog, CreateDialog } from "../collections/dialogs";
import { ImportDialog } from "../collections/ImportDialog";
import { collectionRef, sameItem } from "../collections/store";
import { useApp } from "../context";
import { useEssential } from "../essential";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { ACTIONS, type Action } from "../shell/keymap";
import { Button } from "../ui/button";
import { Pane } from "../ui/pane";
import { cn } from "../ui/cn";
import { Empty } from "../ui/empty";
import { Input } from "../ui/field";
import { Menu, MenuItem } from "../ui/menu";
import { ErrorText } from "../ui/notice";

/** Accueil : une case par collection, favoris d'abord, puis les raccourcis. */
export function StartView({
  keymap,
  onOpen,
}: {
  keymap: Record<Action, string | undefined>;
  onOpen(collection: CollectionInfo): void;
}) {
  const { i18n, transport, collections } = useApp();
  const essential = useEssential();
  const { t } = i18n;
  const list = useSignal(collections.list);
  const favorites = useSignal(collections.favorites);
  const hintId = useId();
  const [dragged, setDragged] = useState<CollectionInfo>();
  const [query, setQuery] = useState("");
  const [dialog, setDialog] = useState<"create" | "clone" | "import">();
  const [showArchived, setShowArchived] = useState(false);
  const [status, setStatus] = useState("");
  const [errors, setErrors] = useState<readonly CoreError[]>([]);
  const fileInput = useRef<HTMLInputElement>(null);

  const wanted = query.trim().toLowerCase();
  const rankOf = (c: CollectionInfo) => {
    const rank = favorites.findIndex((f) => sameItem(f, collectionRef(c.id)));
    return rank < 0 ? Infinity : rank;
  };
  const visible = list
    .filter((c) => (showArchived || !c.archived) && c.name.toLowerCase().includes(wanted))
    .map((c) => ({ c, rank: rankOf(c) }))
    // Deux collections hors favoris : même rang, l'ordre de la liste reste.
    .sort((a, b) => (a.rank === b.rank ? 0 : a.rank - b.rank))
    .map(({ c }) => c);
  const starred = visible.filter((c) => c.favorite);

  const run = (action: () => Promise<unknown>) => {
    setErrors([]);
    setStatus("");
    action().catch((reason: CoreError) => {
      setStatus("");
      setErrors([reason]);
    });
  };
  /** Met un favori à la place d'un autre, tel qu'affiché. */
  const move = (c: CollectionInfo, target: CollectionInfo | undefined) => {
    if (!target?.favorite || target.id === c.id) return;
    run(async () => {
      await collections.moveFavorite(collectionRef(c.id), rankOf(target));
      const position = starred.indexOf(target) + 1;
      setStatus(t("collections-moved", { name: c.name, position }));
    });
  };
  const onTileKey = (e: KeyboardEvent, c: CollectionInfo) => {
    if (!e.altKey || !c.favorite || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    move(c, starred[starred.indexOf(c) + (e.key === "ArrowUp" ? -1 : 1)]);
  };
  const added = async ({ collection, warnings }: Added) => {
    setDialog(undefined);
    await collections.refresh();
    // Un avertissement doit se lire : rester ici plutôt que d'ouvrir par-dessus.
    if (warnings.length) setErrors(warnings);
    else onOpen(collection);
  };
  const exportList = () =>
    run(async () => {
      const text = await transport.collectionsExport();
      if (await transport.saveText("u-fetch-collections.yaml", text)) {
        setStatus(t("collections-exported"));
      }
    });
  const importList = (file: File) =>
    run(async () => {
      setStatus(t("collections-importing"));
      const report = await transport.collectionsImport(await file.text(), (p) =>
        setStatus(
          t("collections-import-progress", { name: p.name, phase: p.phase, percent: p.percent }),
        ),
      );
      setStatus(t("collections-imported", { count: report.added.length }));
      setErrors(report.errors);
      await collections.refresh();
    });
  const addFolder = () =>
    run(async () => {
      const path = await transport.pickFolder();
      if (path) await added(await transport.collectionAdd(path));
    });
  const relocate = (c: CollectionInfo) =>
    run(async () => {
      const path = await transport.pickFolder();
      if (!path) return;
      await transport.collectionRelocate(c.id, path);
      await collections.refresh();
    });

  return (
    <div className="@container flex min-h-0 flex-1 flex-col overflow-auto">
      <Pane className="shrink-0 gap-4 border-b border-border p-5">
        <div className="flex flex-wrap items-center gap-2">
          <div className="min-w-48 flex-1">
            <h1 className="text-[1.5em] font-semibold">{t("collections-title")}</h1>
            <p className="text-fg-muted">{t("app-tagline")}</p>
          </div>
          <Menu
            trigger={
              <Button variant="ghost" size="icon" aria-label={t("collections-all")}>
                <Icon name="action.more" />
              </Button>
            }
          >
            <MenuItem onSelect={() => setShowArchived(!showArchived)}>
              <Icon name="app.collections" />
              {t("collections-show-archived")}
              {showArchived && <Icon name="status.done" className="ml-auto" />}
            </MenuItem>
            <MenuItem onSelect={() => fileInput.current?.click()}>
              <Icon name="action.import" />
              {t("collections-import")}
            </MenuItem>
            <MenuItem disabled={list.length === 0} onSelect={exportList}>
              <Icon name="action.export" />
              {t("collections-export")}
            </MenuItem>
          </Menu>
          <input
            ref={fileInput}
            type="file"
            accept=".yaml,.yml"
            className="hidden"
            aria-label={t("collections-import")}
            onChange={(e) => {
              const file = e.target.files?.[0];
              e.target.value = "";
              if (file) importList(file);
            }}
          />
          <Button onClick={() => setDialog("import")}>
            <Icon name="action.import" />
            {t("import-open")}
          </Button>
          {!essential && (
            <Button onClick={() => setDialog("clone")}>
              <Icon name="git.branch" />
              {t("collections-clone")}
            </Button>
          )}
          <Button onClick={addFolder}>
            <Icon name="collection.open" />
            {t("collections-add")}
          </Button>
          <Button variant="primary" onClick={() => setDialog("create")}>
            <Icon name="action.new" />
            {t("collections-new")}
          </Button>
        </div>
        {list.length > 0 && (
          <Input
            type="search"
            aria-label={t("collections-search")}
            placeholder={t("collections-search")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        )}
        {starred.length > 1 && (
          <p id={hintId} className="text-fg-muted">
            {t("collections-move-hint")}
          </p>
        )}
        <p role="status" className="text-fg-muted empty:hidden">
          {status}
        </p>
        {errors.map((error, index) => (
          <ErrorText key={index} error={error} />
        ))}
      </Pane>

      {visible.length === 0 ? (
        <Pane className="min-h-56 shrink-0 border-b border-border">
          <Empty
            illustration={list.length ? "empty-search" : "no-collection"}
            text={t(list.length ? "collections-no-match" : "collections-empty")}
          />
        </Pane>
      ) : (
        <ul className="grid shrink-0 grid-cols-[repeat(auto-fill,minmax(240px,1fr))]">
          {visible.map((c) => (
            <li
              key={c.id}
              className={cn(
                "relative flex border-r border-b border-border",
                dragged?.id === c.id && "opacity-50",
              )}
              draggable={c.favorite && starred.length > 1}
              onDragStart={(e) => {
                e.dataTransfer.effectAllowed = "move";
                e.dataTransfer.setData("text/plain", c.name);
                setDragged(c);
              }}
              onDragEnd={() => setDragged(undefined)}
              onDragOver={(e) => {
                if (dragged && c.favorite) e.preventDefault();
              }}
              onDrop={(e) => {
                e.preventDefault();
                if (dragged) move(dragged, c);
                setDragged(undefined);
              }}
            >
              <button
                type="button"
                className="flex min-w-0 flex-1 cursor-pointer flex-col gap-3 p-4 text-left hover:bg-bg-hover"
                aria-describedby={c.favorite && starred.length > 1 ? hintId : undefined}
                onClick={() => (c.missing ? relocate(c) : onOpen(c))}
                onKeyDown={(e) => onTileKey(e, c)}
              >
                <span
                  className="flex size-9 items-center justify-center rounded-md bg-bg-selected"
                  style={c.color ? { color: c.color } : undefined}
                >
                  <Icon name="collection.open" />
                </span>
                <span className="w-full truncate pr-6 font-semibold">{c.name}</span>
                {c.missing ? (
                  <span className="text-danger">
                    {t("collections-missing")} · {t("collections-relocate")}
                  </span>
                ) : (
                  <span className="flex w-full items-center gap-1.5 text-fg-muted">
                    {c.branch ? (
                      <>
                        <Icon name="git.branch" className="size-3.5" />
                        <span className="truncate">{c.branch}</span>
                      </>
                    ) : (
                      <span className="truncate">{c.path}</span>
                    )}
                  </span>
                )}
              </button>
              <Button
                variant="ghost"
                size="icon"
                className="absolute top-2 right-2"
                aria-label={t("collections-favorite", { name: c.name })}
                aria-pressed={c.favorite}
                onClick={() => run(() => collections.toggleFavorite(collectionRef(c.id)))}
              >
                <Icon
                  name="action.favorite"
                  className={cn(c.favorite && "text-warning [&>svg]:fill-current")}
                />
              </Button>
            </li>
          ))}
        </ul>
      )}

      <Pane className="shrink-0 gap-3 p-5">
        <h2 className="font-semibold">{t("start-shortcuts")}</h2>
        <dl className="grid grid-cols-1 gap-x-8 gap-y-2 @2xl:grid-cols-2">
          {ACTIONS.filter((action) => keymap[action]).map((action) => (
            <div key={action} className="flex items-center justify-between gap-3">
              <dt className="truncate text-fg-muted">{t(`action-${action.replace(".", "-")}`)}</dt>
              <dd>
                <kbd>{keymap[action]}</kbd>
              </dd>
            </div>
          ))}
        </dl>
      </Pane>

      {dialog === "create" && <CreateDialog onDone={added} onClose={() => setDialog(undefined)} />}
      {dialog === "clone" && <CloneDialog onDone={added} onClose={() => setDialog(undefined)} />}
      {dialog === "import" && (
        <ImportDialog
          onClose={() => setDialog(undefined)}
          onDone={(applied) => {
            setDialog(undefined);
            const first = applied.collections[0];
            if (first) void added(first);
          }}
        />
      )}
    </div>
  );
}
