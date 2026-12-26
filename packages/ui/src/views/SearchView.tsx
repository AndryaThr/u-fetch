import { useEffect, useState } from "react";
import type { CoreError, IndexEntry, SearchHit } from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { Pane } from "../ui/pane";
import { Button } from "../ui/button";
import { Empty } from "../ui/empty";
import { Input, Select } from "../ui/field";
import { SearchReplace } from "./SearchReplace";
import { ErrorText } from "../ui/notice";
import { TemplateText } from "../variables/TemplateText";

const MAX_HITS = 500;

interface Results {
  key: string;
  hits: SearchHit[];
  total?: number;
  error?: CoreError;
}

/** Recherche dans les noms et le contenu des collections, par le cœur. */
export function SearchView({
  collectionId,
  onOpenRequest,
}: {
  collectionId?: string;
  onOpenRequest(collectionId: string, entry: IndexEntry): void;
}) {
  const { i18n, transport, collections, trees, navigation } = useApp();
  const { t } = i18n;
  const list = useSignal(collections.list);
  const [scope, setScope] = useState(collectionId ?? "");
  const [query, setQuery] = useState("");
  const [replacing, setReplacing] = useState(false);
  const [results, setResults] = useState<Results>();
  const wanted = query.trim();
  const key = `${scope}\n${wanted}`;

  useEffect(() => {
    if (!wanted) return;
    let current = true;
    const timer = setTimeout(() => {
      const hits: SearchHit[] = [];
      transport
        .search(wanted, scope || null, (hit) => {
          if (hits.length < MAX_HITS) hits.push(hit);
        })
        .then((total) => current && setResults({ key, hits, total }))
        .catch((error: CoreError) => current && setResults({ key, hits: [], error }));
    }, 200);
    return () => {
      current = false;
      clearTimeout(timer);
      void transport.searchCancel();
    };
  }, [transport, wanted, scope, key]);

  const shown = wanted && results?.key === key ? results : undefined;
  const open = (hit: SearchHit) => {
    const entry = trees
      .get(hit.collectionId)
      .entries()
      .find((e) => e.path === hit.path);
    if (entry?.kind === "folder") navigation.inspect(hit.collectionId, entry.id);
    else if (entry) onOpenRequest(hit.collectionId, entry);
    // Collection pas encore ouverte : l'arbre arrive, l'identifiant suffit à l'éditeur.
    else if (hit.itemId) {
      const name = hit.path.split("/").at(-1) ?? hit.path;
      onOpenRequest(hit.collectionId, {
        id: hit.itemId,
        path: hit.path,
        kind: "request",
        name,
        docs: null,
      });
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <Pane className="shrink-0 flex-row flex-wrap items-center gap-2 border-b border-border p-3">
        <Input
          type="search"
          autoFocus
          className="min-w-48 flex-1"
          aria-label={t("search-query")}
          placeholder={t("search-query")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <Select
          aria-label={t("search-scope")}
          value={scope}
          onChange={(e) => setScope(e.target.value)}
        >
          <option value="">{t("search-scope-all")}</option>
          {list.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </Select>
        <Button
          variant="ghost"
          aria-pressed={replacing}
          onClick={() => setReplacing((open) => !open)}
        >
          {t("search-replace-toggle")}
        </Button>
      </Pane>
      {replacing && <SearchReplace query={wanted} scope={scope} collections={list} />}
      <Pane className="flex-1">
        <p role="status" className="px-4 pt-3 text-fg-muted empty:hidden">
          {wanted && !shown && t("search-running")}
          {shown?.total !== undefined &&
            shown.total > 0 &&
            t("search-count", { count: shown.total })}
          {shown &&
            shown.hits.length === MAX_HITS &&
            ` ${t("search-truncated", { max: MAX_HITS })}`}
        </p>
        <ErrorText error={shown?.error} className="p-4" />
        {shown?.hits.length ? (
          <ul className="min-h-0 flex-1 overflow-auto p-2">
            {shown.hits.map((hit, index) => (
              <li key={index}>
                <button
                  type="button"
                  className="flex w-full cursor-pointer flex-col rounded-md px-2 py-1.5 text-left hover:bg-bg-hover"
                  onClick={() => open(hit)}
                >
                  <span className="w-full truncate font-editor">
                    <TemplateText text={hit.preview} />
                  </span>
                  <span className="w-full truncate text-fg-muted">
                    {t("search-location", {
                      collection: list.find((c) => c.id === hit.collectionId)?.name ?? "",
                      path: hit.path,
                      line: hit.line,
                      column: hit.column,
                    })}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        ) : (
          !shown?.error && (
            <Empty illustration="empty-search" text={t(shown ? "search-empty" : "search-query")} />
          )
        )}
      </Pane>
    </div>
  );
}
