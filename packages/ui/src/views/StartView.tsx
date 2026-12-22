import { useState } from "react";
import type { CollectionInfo, CoreError } from "../bindings";
import { collectionRef } from "../collections/store";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { ACTIONS, type Action } from "../shell/keymap";
import { Button } from "../ui/button";
import { Card } from "../ui/card";
import { cn } from "../ui/cn";
import { Dialog, DialogActions } from "../ui/dialog";
import { Empty } from "../ui/empty";
import { Input } from "../ui/field";

/** Accueil : une carte par collection, favoris d'abord, puis les raccourcis. */
export function StartView({
  keymap,
  onOpen,
}: {
  keymap: Record<Action, string | undefined>;
  onOpen(collection: CollectionInfo): void;
}) {
  const { i18n, transport, collections } = useApp();
  const { t } = i18n;
  const list = useSignal(collections.list);
  const [query, setQuery] = useState("");
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState<CoreError>();

  const wanted = query.trim().toLowerCase();
  const visible = list
    .filter((c) => !c.archived && c.name.toLowerCase().includes(wanted))
    .sort((a, b) => Number(b.favorite) - Number(a.favorite));

  const run = (action: () => Promise<unknown>) => {
    setError(undefined);
    action().catch((reason: CoreError) => setError(reason));
  };
  const addFolder = () =>
    run(async () => {
      const path = await transport.pickFolder();
      if (!path) return;
      const { collection, warnings } = await transport.collectionAdd(path);
      await collections.refresh();
      setError(warnings[0]);
      onOpen(collection);
    });
  const relocate = (c: CollectionInfo) =>
    run(async () => {
      const path = await transport.pickFolder();
      if (!path) return;
      await transport.collectionRelocate(c.id, path);
      await collections.refresh();
    });

  return (
    <div className="@container flex min-h-0 flex-1 flex-col gap-2 overflow-auto">
      <Card className="shrink-0 gap-4 p-5">
        <div className="flex flex-wrap items-center gap-2">
          <div className="min-w-48 flex-1">
            <h1 className="text-[1.5em] font-semibold">{t("collections-title")}</h1>
            <p className="text-fg-muted">{t("app-tagline")}</p>
          </div>
          <Button onClick={addFolder}>
            <Icon name="collection.open" />
            {t("collections-add")}
          </Button>
          <Button variant="primary" onClick={() => setCreating(true)}>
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
        {error && (
          <p role="alert" className="text-danger">
            {i18n.error(error)}
          </p>
        )}
      </Card>

      {visible.length === 0 ? (
        <Card className="min-h-56 shrink-0">
          <Empty
            illustration={list.length ? "empty-search" : "no-collection"}
            text={t(list.length ? "collections-no-match" : "collections-empty")}
          />
        </Card>
      ) : (
        <ul className="grid shrink-0 grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-2">
          {visible.map((c) => (
            <li key={c.id} className="relative flex">
              <button
                type="button"
                className="flex min-w-0 flex-1 cursor-pointer flex-col gap-3 rounded-lg border border-border bg-bg p-4 text-left transition-colors hover:border-accent"
                onClick={() => (c.missing ? relocate(c) : onOpen(c))}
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

      <Card className="shrink-0 gap-3 p-5">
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
      </Card>

      {creating && <CreateDialog onClose={() => setCreating(false)} onCreated={onOpen} />}
    </div>
  );
}

function CreateDialog({
  onClose,
  onCreated,
}: {
  onClose(): void;
  onCreated(collection: CollectionInfo): void;
}) {
  const { i18n, transport, collections, settings } = useApp();
  const { t } = i18n;
  const [name, setName] = useState("");
  const [folder, setFolder] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<CoreError>();

  const create = async () => {
    setBusy(true);
    setError(undefined);
    try {
      const { collection } = await transport.collectionCreate(folder, name.trim());
      await collections.refresh();
      onClose();
      onCreated(collection);
    } catch (reason) {
      setError(reason as CoreError);
      setBusy(false);
    }
  };

  return (
    <Dialog title={t("collection-create-title")} onClose={onClose}>
      <form
        className="flex flex-col gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim() && !busy) void create();
        }}
      >
        <label className="flex flex-col gap-1">
          {t("collection-name")}
          <Input autoFocus value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <div className="flex items-end gap-2">
          <label className="flex min-w-0 flex-1 flex-col gap-1">
            {t("collection-folder")}
            <Input
              value={folder ?? ""}
              placeholder={t("collection-folder-default", {
                folder: settings.get<string>("general.collections.defaultFolder") ?? "",
              })}
              onChange={(e) => setFolder(e.target.value || null)}
            />
          </label>
          <Button
            onClick={() =>
              void transport.pickFolder().then((path) => {
                if (path) setFolder(path);
              })
            }
          >
            {t("collection-browse")}
          </Button>
        </div>
        {error && (
          <p role="alert" className="text-danger">
            {i18n.error(error)}
          </p>
        )}
        <DialogActions>
          <Button onClick={onClose}>{t("collection-cancel")}</Button>
          <Button variant="primary" type="submit" disabled={busy || !name.trim()}>
            {t("collection-create")}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
