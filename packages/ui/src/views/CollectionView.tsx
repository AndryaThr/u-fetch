import type { IndexEntry } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { isRequestKind } from "../tree/TreeCard";
import { Card } from "../ui/card";
import { Empty } from "../ui/empty";
import { Method } from "../ui/method";

/** Au-delà, la liste ne s'affiche qu'en partie : l'arbre et la recherche prennent le relais. */
const MAX_CARDS = 60;

/** Vue d'ensemble d'une collection : son identité, puis une carte par requête. */
export function CollectionView({
  id,
  onOpenRequest,
}: {
  id: string;
  onOpenRequest(entry: IndexEntry): void;
}) {
  const { i18n, collections, trees } = useApp();
  const { t } = i18n;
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
        </p>
      </Card>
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
