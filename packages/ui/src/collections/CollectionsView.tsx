import { createEffect, createSignal, For, on, Show } from "solid-js";
import type { Added, CollectionInfo, CoreError, ItemRef } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Illustration } from "../illustrations";
import { CloneDialog, CreateDialog, EditDialog, RemoveDialog } from "./dialogs";
import { ImportDialog } from "./ImportDialog";
import { collectionRef, sameItem } from "./store";

type Dialog =
  { kind: "create" | "clone" | "import" } | { kind: "remove" | "edit"; collection: CollectionInfo };

/** Nombre de collections récentes affichées. */
const RECENT_COUNT = 5;

/**
 * Écran d'accueil des collections : favoris triables, récents, liste avec
 * recherche floue, création, clone, ajout, retrait, import et export.
 */
export function CollectionsView(props: { onOpen(collection: CollectionInfo): void }) {
  const { i18n, transport, collections } = useApp();
  const { t } = i18n;
  const [query, setQuery] = createSignal("");
  const [showArchived, setShowArchived] = createSignal(false);
  const [matches, setMatches] = createSignal<readonly CollectionInfo[]>();
  const [dialog, setDialog] = createSignal<Dialog>();
  const [notices, setNotices] = createSignal<readonly CoreError[]>([]);
  const [status, setStatus] = createSignal("");
  const [dragged, setDragged] = createSignal<ItemRef>();
  let fileInput: HTMLInputElement | undefined;

  const fail = (error: unknown) => setNotices([error as CoreError]);
  const act = (run: () => Promise<unknown>) => () => {
    setNotices([]);
    setStatus("");
    run().catch(fail);
  };

  const visible = () => collections.list().filter((c) => showArchived() || !c.archived);
  // Recherche floue du cœur sur le nom et les étiquettes ; la plus récente frappe l'emporte.
  let request = 0;
  createEffect(
    on([query, visible], async ([q, list]) => {
      const n = ++request;
      if (!q.trim()) return setMatches(undefined);
      const found = await transport.paletteSearch(
        q,
        list.map((c) => [c.name, ...c.tags].join(" ")),
      );
      if (n === request) setMatches(found.flatMap((m) => list[m.index] ?? []));
    }),
  );
  const shown = () => matches() ?? visible();
  const recent = () =>
    collections
      .recents()
      .filter((r) => r.kind === "collection")
      .flatMap((r) => collections.byId(r.collectionId) ?? [])
      .filter((c) => !c.missing)
      .slice(0, RECENT_COUNT);

  const added = async (result: Added) => {
    setDialog(undefined);
    setNotices(result.warnings);
    await collections.refresh();
    props.onOpen(result.collection);
  };
  const closeAndRefresh = async () => {
    setDialog(undefined);
    await collections.refresh();
  };

  const addExisting = act(async () => {
    const path = await transport.pickFolder();
    if (path) await added(await transport.collectionAdd(path));
  });
  const relocate = (c: CollectionInfo) =>
    act(async () => {
      const path = await transport.pickFolder();
      if (!path) return;
      await transport.collectionRelocate(c.id, path);
      await collections.refresh();
    });
  const exportList = act(async () => {
    const text = await transport.collectionsExport();
    if (await transport.saveText("u-fetch-collections.yaml", text)) {
      setStatus(t("collections-exported"));
    }
  });
  const importList = async (file: File | undefined) => {
    if (!file) return;
    setNotices([]);
    setStatus(t("collections-importing"));
    try {
      const report = await transport.collectionsImport(await file.text(), (p) =>
        setStatus(
          t("collections-import-progress", { name: p.name, phase: p.phase, percent: p.percent }),
        ),
      );
      setStatus(t("collections-imported", { count: report.added.length }));
      setNotices(report.errors);
      await collections.refresh();
    } catch (error) {
      setStatus("");
      fail(error);
    }
  };

  const favoriteLabel = (f: ItemRef) => {
    const name = collections.byId(f.collectionId)?.name ?? f.collectionId;
    return f.kind === "collection"
      ? name
      : t("collections-item-favorite", { collection: name, item: f.itemId ?? "" });
  };
  const move = (f: ItemRef, to: number) =>
    act(async () => {
      await collections.moveFavorite(f, to);
      setStatus(t("collections-moved", { name: favoriteLabel(f), position: to + 1 }));
    })();
  const onFavoriteKey = (e: KeyboardEvent, f: ItemRef, index: number) => {
    if (!e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    const to = index + (e.key === "ArrowUp" ? -1 : 1);
    const last = collections.favorites().length - 1;
    if (to === Math.min(Math.max(to, 0), last)) move(f, to);
  };
  const openFavorite = (f: ItemRef) => {
    const c = collections.byId(f.collectionId);
    if (c && !c.missing) props.onOpen(c);
  };
  // Rang dans la liste des collections favorites : raccourci `Ctrl+<n>`.
  const shortcut = (c: CollectionInfo) => {
    const index = collections.favoriteCollections().findIndex((f) => f.id === c.id);
    return index !== -1 && index < 9 ? `Ctrl+${index + 1}` : undefined;
  };

  return (
    <section class="uf-collections" aria-labelledby="uf-collections-title">
      <div class="uf-toolbar">
        <h2 id="uf-collections-title">{t("collections-title")}</h2>
        <button type="button" onClick={() => setDialog({ kind: "create" })}>
          <Icon name="action.new" /> {t("collections-new")}
        </button>
        <button type="button" onClick={() => setDialog({ kind: "clone" })}>
          <Icon name="collection.clone" /> {t("collections-clone")}
        </button>
        <button type="button" onClick={addExisting}>
          <Icon name="collection.add" /> {t("collections-add")}
        </button>
        <button type="button" onClick={() => setDialog({ kind: "import" })}>
          <Icon name="action.import" /> {t("import-open")}
        </button>
        <button type="button" onClick={() => fileInput?.click()}>
          <Icon name="action.import" /> {t("collections-import")}
        </button>
        <input
          ref={(el) => (fileInput = el)}
          type="file"
          accept=".yaml,.yml"
          class="uf-sr-only"
          tabindex="-1"
          aria-label={t("collections-import")}
          onChange={(e) => {
            void importList(e.currentTarget.files?.[0]);
            e.currentTarget.value = "";
          }}
        />
        <button type="button" onClick={exportList} disabled={collections.list().length === 0}>
          <Icon name="action.export" /> {t("collections-export")}
        </button>
      </div>

      <p class="uf-muted" role="status">
        {status()}
      </p>
      <For each={notices()}>
        {(notice) => (
          <p class="uf-warning" role="alert">
            {i18n.error(notice)}
          </p>
        )}
      </For>
      <Show when={collections.error()}>
        {(error) => (
          <p class="uf-error" role="alert">
            {i18n.error(error())}
          </p>
        )}
      </Show>

      <Show when={collections.favorites().length > 0}>
        <h3 id="uf-favorites-title">{t("collections-favorites")}</h3>
        <p id="uf-favorites-hint" class="uf-muted">
          {t("collections-move-hint")}
        </p>
        <ol class="uf-favorites" aria-labelledby="uf-favorites-title">
          <For each={collections.favorites()}>
            {(f, index) => (
              <li
                draggable="true"
                classList={{ "uf-dragging": !!dragged() && sameItem(dragged()!, f) }}
                onDragStart={(e) => {
                  setDragged(f);
                  e.dataTransfer?.setData("text/plain", favoriteLabel(f));
                }}
                onDragEnd={() => setDragged(undefined)}
                onDragOver={(e) => e.preventDefault()}
                onDrop={(e) => {
                  e.preventDefault();
                  const from = dragged();
                  setDragged(undefined);
                  if (from && !sameItem(from, f)) move(from, index());
                }}
              >
                <Icon name="action.drag" class="uf-drag-handle" />
                <button
                  type="button"
                  class="uf-link"
                  aria-describedby="uf-favorites-hint"
                  onClick={() => openFavorite(f)}
                  onKeyDown={(e) => onFavoriteKey(e, f, index())}
                >
                  {favoriteLabel(f)}
                </button>
                <Show when={collections.byId(f.collectionId)}>
                  {(c) => <Show when={shortcut(c())}>{(keys) => <kbd>{keys()}</kbd>}</Show>}
                </Show>
              </li>
            )}
          </For>
        </ol>
      </Show>

      <Show when={recent().length > 0}>
        <h3 id="uf-recents-title">{t("collections-recents")}</h3>
        <ul class="uf-recents" aria-labelledby="uf-recents-title">
          <For each={recent()}>
            {(c) => (
              <li>
                <button type="button" class="uf-link" onClick={() => props.onOpen(c)}>
                  {c.name}
                </button>
              </li>
            )}
          </For>
        </ul>
      </Show>

      <h3 id="uf-all-title">{t("collections-all")}</h3>
      <div class="uf-toolbar">
        <input
          type="search"
          aria-label={t("collections-search")}
          placeholder={t("collections-search")}
          value={query()}
          onInput={(e) => setQuery(e.currentTarget.value)}
        />
        <label class="uf-check">
          <input
            type="checkbox"
            checked={showArchived()}
            onChange={(e) => setShowArchived(e.currentTarget.checked)}
          />
          {t("collections-show-archived")}
        </label>
      </div>
      <Show
        when={shown().length > 0}
        fallback={
          <div class="uf-empty">
            <Show
              when={collections.list().length === 0}
              fallback={
                <>
                  <Illustration name="empty-search" />
                  <p class="uf-muted">{t("collections-no-match")}</p>
                </>
              }
            >
              <Illustration name="no-collection" />
              <p class="uf-muted">{t("collections-empty")}</p>
            </Show>
          </div>
        }
      >
        <ul class="uf-collection-list" aria-labelledby="uf-all-title">
          <For each={shown()}>
            {(c) => (
              <li class="uf-collection-row" classList={{ "uf-missing": c.missing }}>
                <span
                  class="uf-swatch"
                  style={{ background: c.color ?? "transparent" }}
                  aria-hidden="true"
                />
                <div class="uf-collection-main">
                  <button
                    type="button"
                    class="uf-link"
                    disabled={c.missing}
                    onClick={() => props.onOpen(c)}
                  >
                    {c.name}
                  </button>
                  <span class="uf-muted uf-path">{c.path}</span>
                  <span class="uf-collection-meta">
                    <Show when={c.branch}>
                      {(branch) => (
                        <span class="uf-badge">
                          <Icon name="git.branch" label={t("collections-branch")} />
                          {branch()}
                        </span>
                      )}
                    </Show>
                    <For each={c.tags}>{(tag) => <span class="uf-badge">{tag}</span>}</For>
                    <Show when={c.archived}>
                      <span class="uf-badge">
                        <Icon name="collection.archived" /> {t("collections-archived")}
                      </span>
                    </Show>
                    <Show when={c.missing}>
                      <span class="uf-warning">
                        <Icon name="status.error" /> {t("collections-missing")}
                      </span>
                      <button type="button" onClick={relocate(c)}>
                        <Icon name="collection.relocate" /> {t("collections-relocate")}
                      </button>
                    </Show>
                  </span>
                </div>
                <div class="uf-row-actions">
                  <button
                    type="button"
                    class="uf-icon-button"
                    aria-pressed={c.favorite}
                    aria-label={t("collections-favorite", { name: c.name })}
                    title={t("collections-favorite", { name: c.name })}
                    onClick={act(() => collections.toggleFavorite(collectionRef(c.id)))}
                  >
                    <Icon name="action.favorite" />
                  </button>
                  <button
                    type="button"
                    class="uf-icon-button"
                    aria-label={t("collections-edit", { name: c.name })}
                    title={t("collections-edit", { name: c.name })}
                    onClick={() => setDialog({ kind: "edit", collection: c })}
                  >
                    <Icon name="action.edit" />
                  </button>
                  <button
                    type="button"
                    class="uf-icon-button"
                    aria-label={t("collections-remove", { name: c.name })}
                    title={t("collections-remove", { name: c.name })}
                    onClick={() => setDialog({ kind: "remove", collection: c })}
                  >
                    <Icon name="action.delete" />
                  </button>
                </div>
              </li>
            )}
          </For>
        </ul>
      </Show>

      <Show when={dialog()} keyed>
        {(d) => {
          const close = () => setDialog(undefined);
          switch (d.kind) {
            case "create":
              return <CreateDialog onDone={added} onClose={close} />;
            case "clone":
              return <CloneDialog onDone={added} onClose={close} />;
            case "import":
              return (
                <ImportDialog
                  onDone={(applied) =>
                    applied.collection ? void added(applied.collection) : close()
                  }
                  onClose={close}
                />
              );
            case "remove":
              return (
                <RemoveDialog collection={d.collection} onDone={closeAndRefresh} onClose={close} />
              );
            case "edit":
              return (
                <EditDialog collection={d.collection} onDone={closeAndRefresh} onClose={close} />
              );
          }
        }}
      </Show>
    </section>
  );
}
