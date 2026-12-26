import { useState } from "react";
import type { CollectionInfo, IndexEntry } from "../bindings";
import { EditDialog, RemoveDialog } from "../collections/dialogs";
import { ExportDialog } from "../collections/ExportDialog";
import { ImportDialog } from "../collections/ImportDialog";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { FolderDescription } from "../richtext/FolderDescription";
import { isRequestKind } from "../tree/TreePane";
import { Button } from "../ui/button";
import { Pane } from "../ui/pane";
import { Empty } from "../ui/empty";
import { Method } from "../ui/method";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";
import { sharedPaths, TemplateText } from "../variables/TemplateText";

/** Au-delà, la liste ne s'affiche qu'en partie : l'arbre et la recherche prennent le relais. */
const MAX_SHOWN = 60;

/** Vue d'ensemble d'une collection : son identité, puis une case par requête. */
export function CollectionView({
  id,
  onOpen,
  onOpenRequest,
  onRemoved,
}: {
  id: string;
  onOpen(collection: CollectionInfo): void;
  onOpenRequest(entry: IndexEntry): void;
  onRemoved(): void;
}) {
  const { i18n, collections, trees } = useApp();
  const { t } = i18n;
  const { error, run } = useTask();
  const [dialog, setDialog] = useState<"edit" | "remove" | "import" | "export">();
  const [status, setStatus] = useState("");
  const close = () => setDialog(undefined);
  const collection = useSignal(collections.list).find((c) => c.id === id);
  const requests = useSignal(trees.get(id).entries).filter((e) => isRequestKind(e.kind));
  const sharedPath = sharedPaths(requests);

  if (!collection) {
    return (
      <Pane className="flex-1">
        <Empty illustration="collection-missing" text={t("collection-unknown")} />
      </Pane>
    );
  }
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-auto">
      <Pane className="shrink-0 gap-1 border-b border-border p-5">
        <h1 className="text-[1.5em] font-semibold">{collection.name}</h1>
        <p className="flex flex-wrap items-center gap-x-4 gap-y-1 text-fg-muted">
          <span className="truncate">{collection.path}</span>
          {collection.branch && (
            <span className="flex items-center gap-1.5">
              <Icon name="git.branch" className="size-3.5" />
              {collection.branch}
            </span>
          )}
          {collection.tags.map((tag) => (
            <span key={tag} className="rounded-full border border-border px-2">
              {tag}
            </span>
          ))}
        </p>
        <div className="flex flex-wrap gap-2 pt-3">
          <Button onClick={() => setDialog("import")}>
            <Icon name="action.import" />
            {t("import-open")}
          </Button>
          <Button onClick={() => setDialog("export")}>
            <Icon name="action.export" />
            {t("export-open")}
          </Button>
          <Button onClick={() => setDialog("edit")}>
            <Icon name="action.edit" />
            {t("collections-edit", { name: "" }).trim()}
          </Button>
          <Button variant="danger" onClick={() => setDialog("remove")}>
            {t("collection-remove-confirm")}
          </Button>
        </div>
        {/* Lue après coup : au-dessus des boutons, elle les déplacerait sous le clic. */}
        <FolderDescription collectionId={id} path={null} className="max-w-3xl pt-3" />
        <ErrorText error={error} />
        <p role="status" className="text-fg-muted empty:hidden">
          {status}
        </p>
      </Pane>
      {dialog === "edit" && (
        <EditDialog
          collection={collection}
          onClose={close}
          onDone={() => {
            close();
            void run(collections.refresh);
          }}
        />
      )}
      {dialog === "remove" && (
        <RemoveDialog
          collection={collection}
          onClose={close}
          onDone={() => {
            onRemoved();
            void collections.refresh();
          }}
        />
      )}
      {dialog === "export" && <ExportDialog collectionId={id} onClose={close} />}
      {dialog === "import" && (
        <ImportDialog
          collectionId={id}
          onClose={close}
          onDone={({ collections: added }) => {
            close();
            const names = added.map((one) => one.collection.name).join(", ");
            setStatus(t("import-done", { name: names || collection.name }));
            const first = added[0]?.collection;
            if (first) void run(collections.refresh).then(() => onOpen(first));
          }}
        />
      )}
      {requests.length === 0 ? (
        <Pane className="flex-1">
          <Empty illustration="empty-collection" text={t("tree-empty")} />
        </Pane>
      ) : (
        <ul className="grid shrink-0 grid-cols-[repeat(auto-fill,minmax(240px,1fr))]">
          {requests.slice(0, MAX_SHOWN).map((entry) => (
            <li key={entry.path} className="flex border-r border-b border-border">
              <button
                type="button"
                className="flex min-w-0 flex-1 cursor-pointer flex-col justify-center gap-1.5 p-3 text-left hover:bg-bg-hover"
                onClick={() => onOpenRequest(entry)}
              >
                <span className="flex w-full items-center gap-2">
                  <Method method={entry.method ?? "POST"} />
                  <span className="truncate leading-none font-semibold">{entry.name}</span>
                </span>
                <span className="w-full truncate text-fg-muted">
                  <TemplateText
                    text={entry.url ?? ""}
                    collectionId={id}
                    path={sharedPath(entry.path)}
                  />
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
