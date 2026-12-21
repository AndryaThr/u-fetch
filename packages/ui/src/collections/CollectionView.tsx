import { createSignal, For, Show } from "solid-js";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Illustration } from "../illustrations";
import { HistoryDialog } from "../history/HistoryDialog";
import { CookieDialog } from "../cookies/CookieDialog";
import { GitDialog } from "../git/GitDialog";
import { RunnerDialog } from "../runner/RunnerDialog";
import type { ImportApplied } from "../bindings";
import { ImportDialog } from "./ImportDialog";

/** Onglet d'une collection ouverte. L'arbre des requêtes arrive au plan 12. */
export function CollectionView(props: { id: string }) {
  const { i18n, collections, transport } = useApp();
  const { t } = i18n;
  const [importOpen, setImportOpen] = createSignal(false);
  const [status, setStatus] = createSignal("");
  const imported = async (applied: ImportApplied) => {
    setImportOpen(false);
    if (applied.collection) await collections.refresh();
    setStatus(
      t("import-done", { name: applied.collection?.collection.name ?? collection()?.name ?? "" }),
    );
  };
  const exportPostman = async () => {
    setStatus("");
    try {
      if (await transport.exportPostman(props.id, null)) setStatus(t("export-done"));
    } catch (error) {
      setStatus(i18n.error(error as Parameters<typeof i18n.error>[0]));
    }
  };
  const collection = () => collections.byId(props.id);
  const [historyOpen, setHistoryOpen] = createSignal(false);
  const [cookiesOpen, setCookiesOpen] = createSignal(false);
  const [gitOpen, setGitOpen] = createSignal(false);
  const [runnerOpen, setRunnerOpen] = createSignal(false);
  return (
    <div class="uf-view">
      <Show
        when={collection()}
        fallback={
          <div class="uf-empty">
            <Illustration name="collection-missing" />
            <p class="uf-muted">{t("collection-unknown")}</p>
          </div>
        }
      >
        {(c) => (
          <>
            <h1>{c().name}</h1>
            <p class="uf-muted uf-path">{c().path}</p>
            <p class="uf-collection-meta">
              <Show when={c().branch}>
                {(branch) => (
                  <span class="uf-badge">
                    <Icon name="git.branch" label={t("collections-branch")} />
                    {branch()}
                  </span>
                )}
              </Show>
              <For each={c().tags}>{(tag) => <span class="uf-badge">{tag}</span>}</For>
            </p>
            <Show
              when={!c().missing}
              fallback={
                <div class="uf-empty">
                  <Illustration name="collection-missing" />
                  <p class="uf-warning">{t("collections-missing")}</p>
                </div>
              }
            >
              <p class="uf-collection-actions">
                <button type="button" class="uf-primary" onClick={() => setHistoryOpen(true)}>
                  {t("history-open")}
                </button>
                <button type="button" onClick={() => setCookiesOpen(true)}>
                  {t("cookies-open")}
                </button>
                <button type="button" onClick={() => setGitOpen(true)}>
                  {t("git-open")}
                </button>
                <button type="button" onClick={() => setRunnerOpen(true)}>
                  {t("runner-open")}
                </button>
                <button type="button" onClick={() => setImportOpen(true)}>
                  {t("import-open")}
                </button>
                <button type="button" onClick={() => void exportPostman()}>
                  {t("export-postman")}
                </button>
              </p>
              <p class="uf-muted" role="status">
                {status()}
              </p>
              <Show when={importOpen()}>
                <ImportDialog
                  collectionId={props.id}
                  onDone={(applied) => void imported(applied)}
                  onClose={() => setImportOpen(false)}
                />
              </Show>
              <Show when={historyOpen()}>
                <HistoryDialog collectionId={props.id} onClose={() => setHistoryOpen(false)} />
              </Show>
              <Show when={cookiesOpen()}>
                <CookieDialog collectionId={props.id} onClose={() => setCookiesOpen(false)} />
              </Show>
              <Show when={gitOpen()}>
                <GitDialog collectionId={props.id} onClose={() => setGitOpen(false)} />
              </Show>
              <Show when={runnerOpen()}>
                <RunnerDialog collectionId={props.id} onClose={() => setRunnerOpen(false)} />
              </Show>
              <div class="uf-empty">
                <Illustration name="empty-collection" />
                <p class="uf-muted">{t("collection-empty")}</p>
              </div>
            </Show>
          </>
        )}
      </Show>
    </div>
  );
}
