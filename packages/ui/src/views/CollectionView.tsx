import { useState } from "react";
import type { CollectionInfo, IndexEntry } from "../bindings";
import { EditDialog, RemoveDialog } from "../collections/dialogs";
import { ImportDialog } from "../collections/ImportDialog";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { isRequestKind } from "../tree/TreeCard";
import { Button } from "../ui/button";
import { Card } from "../ui/card";
import { Empty } from "../ui/empty";
import { Method } from "../ui/method";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";

/** Au-delà, la liste ne s'affiche qu'en partie : l'arbre et la recherche prennent le relais. */
const MAX_CARDS = 60;

/** Vue d'ensemble d'une collection : son identité, puis une carte par requête. */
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
  const { i18n, collections, trees, transport } = useApp();
  const { t } = i18n;
  const { error, run } = useTask();
  const [dialog, setDialog] = useState<"edit" | "remove" | "import">();
  const [status, setStatus] = useState("");
  const close = () => setDialog(undefined);
  const collection = useSignal(collections.list).find((c) => c.id === id);
  const requests = useSignal(trees.get(id).entries).filter((e) => isRequestKind(e.kind));

  if (!collection) {
    return (
      <Card className="flex-1">
        <Empty illustration="collection-missing" text={t("collection-unknown")} />
      </Card>
    );
  }
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto">
      <Card className="shrink-0 gap-1 p-5">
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
          <Button
            onClick={() => {
              setStatus("");
              void run(async () => {
                if (await transport.exportPostman(id, null)) setStatus(t("export-done"));
              });
            }}
          >
            <Icon name="action.export" />
            {t("export-postman")}
          </Button>
          <Button onClick={() => setDialog("edit")}>
            <Icon name="action.edit" />
            {t("collections-edit", { name: "" }).trim()}
          </Button>
          <Button variant="danger" onClick={() => setDialog("remove")}>
            {t("collection-remove-confirm")}
          </Button>
        </div>
        <ErrorText error={error} />
        <p role="status" className="text-fg-muted empty:hidden">
          {status}
        </p>
      </Card>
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
      {dialog === "import" && (
        <ImportDialog
          collectionId={id}
          onClose={close}
          onDone={({ collection: added }) => {
            close();
            setStatus(t("import-done", { name: added?.collection.name ?? collection.name }));
            if (added) void run(collections.refresh).then(() => onOpen(added.collection));
          }}
        />
      )}
      {requests.length === 0 ? (
        <Card className="flex-1">
          <Empty illustration="empty-collection" text={t("tree-empty")} />
        </Card>
      ) : (
        <ul className="grid shrink-0 grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-2">
          {requests.slice(0, MAX_CARDS).map((entry) => (
            <li key={entry.path} className="flex">
              <button
                type="button"
                className="flex min-w-0 flex-1 cursor-pointer flex-col gap-1.5 rounded-lg border border-border bg-bg p-3 text-left transition-colors hover:border-accent"
                onClick={() => onOpenRequest(entry)}
              >
                <span className="flex w-full items-center gap-2">
                  <Method method={entry.method ?? "POST"} />
                  <span className="truncate font-semibold">{entry.name}</span>
                </span>
                <span className="w-full truncate text-fg-muted">{entry.url}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
