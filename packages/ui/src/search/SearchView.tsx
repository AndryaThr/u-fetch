import { createEffect, createSignal, createUniqueId, For, on, onCleanup, Show } from "solid-js";
import type { CollectionInfo, IndexEntry, SearchHit } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Illustration } from "../illustrations";

/** Délai de frappe avant de lancer la recherche. */
const DEBOUNCE_MS = 200;
/** Limite du cœur (`search::MAX_HITS`) : au-delà, les résultats sont tronqués. */
const MAX_HITS = 1000;

interface NameHit {
  collection: CollectionInfo;
  entry: IndexEntry;
  positions: ReadonlySet<number>;
}

/**
 * Recherche dans une collection ou dans toutes : noms d'éléments (recherche
 * floue sur l'arbre) et contenu des fichiers (URL, headers, bodies, scripts),
 * reçu au fil de l'eau.
 */
export function SearchView(props: {
  collectionId?: string;
  onOpen(collection: CollectionInfo): void;
}) {
  const { i18n, transport, collections, trees } = useApp();
  const { t } = i18n;
  const id = createUniqueId();
  const [query, setQuery] = createSignal("");
  const [scope, setScope] = createSignal<string>(props.collectionId ?? "all");
  const [hits, setHits] = createSignal<readonly SearchHit[]>([]);
  const [names, setNames] = createSignal<readonly NameHit[]>([]);
  const [busy, setBusy] = createSignal(false);
  const [count, setCount] = createSignal<number>();
  let generation = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => {
    clearTimeout(timer);
    if (busy()) void transport.searchCancel();
  });

  const scoped = () =>
    collections.list().filter((c) => !c.missing && (scope() === "all" || c.id === scope()));

  const searchNames = async (q: string, n: number) => {
    // Une seule collection : son arbre est ouvert au besoin ; toutes : seulement les arbres déjà ouverts.
    const entries = scoped().flatMap((collection) => {
      const tree = scope() === "all" ? trees.peek(collection.id) : trees.get(collection.id);
      return (tree?.entries() ?? []).map((entry) => ({ collection, entry }));
    });
    const matches = await transport.paletteSearch(
      q,
      entries.map((e) => e.entry.name),
    );
    if (n !== generation) return;
    setNames(
      matches.slice(0, 50).flatMap((m) => {
        const e = entries[m.index];
        return e ? [{ ...e, positions: new Set(m.positions) }] : [];
      }),
    );
  };

  const searchContent = async (q: string, n: number) => {
    const found: SearchHit[] = [];
    let scheduled = false;
    // Les occurrences arrivent par rafales : un rendu par image au plus.
    const flush = () => {
      scheduled = false;
      if (n === generation) setHits([...found]);
    };
    setBusy(true);
    try {
      const total = await transport.search(q, scope() === "all" ? null : scope(), (hit) => {
        found.push(hit);
        if (!scheduled) {
          scheduled = true;
          requestAnimationFrame(flush);
        }
      });
      if (n === generation) {
        flush();
        setCount(total);
      }
    } finally {
      if (n === generation) setBusy(false);
    }
  };

  createEffect(
    on([query, scope], ([q]) => {
      clearTimeout(timer);
      const n = ++generation;
      if (busy()) void transport.searchCancel();
      setHits([]);
      setNames([]);
      setCount(undefined);
      if (!q.trim()) return setBusy(false);
      timer = setTimeout(() => {
        void searchNames(q, n);
        void searchContent(q, n).catch(() => {});
      }, DEBOUNCE_MS);
    }),
  );

  const nameOf = (collectionId: string) => collections.byId(collectionId)?.name ?? collectionId;
  const open = (collectionId: string) => {
    const c = collections.byId(collectionId);
    if (c && !c.missing) props.onOpen(c);
  };
  // Découpe `text` autour des occurrences de `q` (sans casse) pour les surligner.
  const highlight = (text: string, q: string) => {
    const lower = text.toLowerCase();
    const needle = q.toLowerCase();
    const parts: { text: string; mark: boolean }[] = [];
    let from = 0;
    for (let at = lower.indexOf(needle); needle && at !== -1; at = lower.indexOf(needle, from)) {
      if (from < at) parts.push({ text: text.slice(from, at), mark: false });
      parts.push({ text: text.slice(at, at + needle.length), mark: true });
      from = at + needle.length;
    }
    if (from < text.length) parts.push({ text: text.slice(from), mark: false });
    return parts;
  };

  return (
    <div class="uf-view uf-search">
      <h1>{t("search-title")}</h1>
      <div class="uf-toolbar">
        <input
          type="search"
          class="uf-search-input"
          aria-label={t("search-query")}
          placeholder={t("search-query")}
          value={query()}
          ref={(el) => queueMicrotask(() => el.focus())}
          onInput={(e) => setQuery(e.currentTarget.value)}
        />
        <label for={`${id}-scope`}>{t("search-scope")}</label>
        <select id={`${id}-scope`} onChange={(e) => setScope(e.currentTarget.value)}>
          <option value="all" selected={scope() === "all"}>
            {t("search-scope-all")}
          </option>
          <For each={collections.list().filter((c) => !c.missing)}>
            {(c) => (
              <option value={c.id} selected={scope() === c.id}>
                {c.name}
              </option>
            )}
          </For>
        </select>
      </div>
      <p class="uf-muted" role="status">
        <Show
          when={busy()}
          fallback={count() === undefined ? "" : t("search-count", { count: count()! })}
        >
          {t("search-running")}
        </Show>
        <Show when={MAX_HITS <= (count() ?? 0)}> {t("search-truncated", { max: MAX_HITS })}</Show>
      </p>

      <Show when={names().length > 0}>
        <h2 id={`${id}-names`}>{t("search-names")}</h2>
        <ul class="uf-search-results" aria-labelledby={`${id}-names`}>
          <For each={names()}>
            {(hit) => (
              <li>
                <button type="button" class="uf-link" onClick={() => open(hit.collection.id)}>
                  <Icon name={hit.entry.kind === "folder" ? "tree.folder" : "protocol.http"} />
                  <For each={Array.from(hit.entry.name)}>
                    {(char, i) => (hit.positions.has(i()) ? <mark>{char}</mark> : char)}
                  </For>
                </button>
                <span class="uf-muted"> {hit.collection.name}</span>
              </li>
            )}
          </For>
        </ul>
      </Show>

      <Show when={hits().length > 0}>
        <h2 id={`${id}-content`}>{t("search-content")}</h2>
        <ul class="uf-search-results" aria-labelledby={`${id}-content`}>
          <For each={hits()}>
            {(hit) => (
              <li>
                <button type="button" class="uf-link" onClick={() => open(hit.collectionId)}>
                  <span class="uf-path">
                    {t("search-location", {
                      collection: nameOf(hit.collectionId),
                      path: hit.path,
                      line: hit.line,
                      column: hit.column,
                    })}
                  </span>
                </button>
                <code class="uf-search-preview">
                  <For each={highlight(hit.preview, query())}>
                    {(part) => (part.mark ? <mark>{part.text}</mark> : part.text)}
                  </For>
                </code>
              </li>
            )}
          </For>
        </ul>
      </Show>

      <Show when={query().trim() && !busy() && count() === 0 && names().length === 0}>
        <div class="uf-empty">
          <Illustration name="empty-search" />
          <p class="uf-muted">{t("search-empty")}</p>
        </div>
      </Show>
    </div>
  );
}
