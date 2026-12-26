import { useCallback, useEffect, useRef, useState } from "react";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { ConfirmDialog, ErrorText } from "../ui/notice";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import { useTask } from "../ui/useTask";
import { Conflicts } from "./Conflicts";
import { GitBranches } from "./GitBranches";
import { GitChanges } from "./GitChanges";
import { GitHistory } from "./GitHistory";
import { GitRebase } from "./GitRebase";
import { GitRemotes } from "./GitRemotes";
import type { GitSnapshot } from "./GitShared";
import { GitStash } from "./GitStash";
import { GitTags } from "./GitTags";
import { GitTools } from "./GitTools";
import { GitUndo } from "./GitUndo";

const PAGE = 100;

/** Dépôt Git de la collection : onglets Changements, Historique, Branches, Remotes, Stash, Tags, Conflits, Annuler et Outils (plans 21, 36, 37). */
export function GitDialog({ collectionId, onClose }: { collectionId: string; onClose(): void }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const [state, setState] = useState<GitSnapshot>();
  const [tab, setTab] = useState("changes");
  const [aborting, setAborting] = useState(false);

  const read = useCallback(async (): Promise<GitSnapshot> => {
    const [
      overview,
      files,
      graph,
      branches,
      conflicts,
      driver,
      remotes,
      tags,
      stashes,
      extras,
      reflog,
      ignore,
      remoteBranches,
      scan,
      environments,
    ] = await Promise.all([
      transport.gitOverview(collectionId),
      transport.gitStatus(collectionId),
      transport.gitGraph(collectionId, 0, PAGE),
      transport.gitBranches(collectionId),
      transport.gitConflicts(collectionId),
      transport.gitDriverInstalled(collectionId),
      transport.gitRemotes(collectionId),
      transport.gitTags(collectionId),
      transport.gitStashList(collectionId),
      transport.gitExtras(collectionId),
      transport.gitReflog(collectionId, 50),
      transport.gitReadIgnore(collectionId),
      transport.gitRemoteBranches(collectionId),
      transport.secretScan(collectionId, true),
      transport.environmentsList(collectionId),
    ]);
    return {
      overview,
      files,
      graph,
      branches,
      conflicts,
      driver,
      remotes,
      tags,
      stashes,
      extras,
      reflog,
      ignore,
      remoteBranches,
      scan,
      environments,
    };
  }, [transport, collectionId]);

  useEffect(() => void read().then(setState, setError), [read, setError]);

  /** Lance une commande puis relit tout : elle peut changer fichiers et commits. */
  const act = useCallback(
    (action: () => Promise<unknown>) =>
      void run(async () => {
        try {
          await action();
        } finally {
          setState(await read());
        }
      }),
    [run, read],
  );

  // Un conflit ou une opération en cours s'affiche d'abord.
  const pending = (state?.conflicts.length ?? 0) > 0 || !!state?.overview.operation;
  const wasPending = useRef(false);
  useEffect(() => {
    if (pending && !wasPending.current) setTab("conflicts");
    wasPending.current = pending;
  }, [pending]);

  const { overview, conflicts = [] } = state ?? {};

  return (
    <Dialog
      title={t("git-title")}
      className="top-[4vh] h-[92vh] max-h-[92vh] w-[min(1180px,96vw)]"
      onClose={onClose}
    >
      <ErrorText error={error} />
      {overview && (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          <p className="flex items-center gap-2 font-semibold">
            <span>{overview.branch ?? "—"}</span>
            {overview.upstream && <span className="text-fg-muted">→ {overview.upstream}</span>}
          </p>
          <p className="text-fg-muted">
            {[
              t("git-ahead", { count: overview.ahead }),
              t("git-behind", { count: overview.behind }),
              t("git-dirty", { count: overview.dirtyCount }),
            ].join(" · ")}
          </p>
          {overview.operation && (
            <p className="text-warning">{t("git-operation", { name: overview.operation })}</p>
          )}
        </div>
      )}
      {state && overview && (
        <div className="flex flex-wrap gap-2">
          <Button
            disabled={busy}
            onClick={() => act(() => transport.gitFetch(collectionId, null, false, false))}
          >
            {t("git-fetch")}
          </Button>
          <Button disabled={busy} onClick={() => act(() => transport.gitPull(collectionId, null))}>
            {t("git-pull")}
          </Button>
          <Button
            disabled={busy}
            onClick={() => act(() => transport.gitPush(collectionId, null, !overview.upstream))}
          >
            {t("git-push")}
          </Button>
          <Button variant="ghost" disabled={busy} onClick={() => act(async () => {})}>
            {t("git-refresh")}
          </Button>
        </div>
      )}

      {state && (
        <Tabs value={tab} onValueChange={setTab} className="min-h-0 flex-1">
          <TabsList>
            <TabsTrigger value="changes">{t("git-tab-changes")}</TabsTrigger>
            <TabsTrigger value="history">{t("git-tab-history")}</TabsTrigger>
            <TabsTrigger value="branches">{t("git-tab-branches")}</TabsTrigger>
            <TabsTrigger value="rebase">{t("git-tab-rebase")}</TabsTrigger>
            <TabsTrigger value="remotes">{t("git-tab-remotes")}</TabsTrigger>
            <TabsTrigger value="stash">{t("git-tab-stash")}</TabsTrigger>
            <TabsTrigger value="tags">{t("git-tab-tags")}</TabsTrigger>
            <TabsTrigger value="conflicts">{t("git-tab-conflicts")}</TabsTrigger>
            <TabsTrigger value="undo">{t("git-tab-undo")}</TabsTrigger>
            <TabsTrigger value="tools">{t("git-tab-tools")}</TabsTrigger>
          </TabsList>

          <TabsContent value="changes" className="flex min-h-0 flex-col pt-2">
            <GitChanges
              collectionId={collectionId}
              snapshot={state}
              busy={busy}
              act={act}
              run={run}
              setError={setError}
            />
          </TabsContent>
          <TabsContent value="history" className="flex min-h-0 flex-col pt-2">
            <GitHistory
              collectionId={collectionId}
              snapshot={state}
              busy={busy}
              act={act}
              run={run}
              setError={setError}
            />
          </TabsContent>
          <TabsContent value="branches" className="flex min-h-0 flex-col pt-2">
            <GitBranches
              collectionId={collectionId}
              snapshot={state}
              busy={busy}
              act={act}
              run={run}
              setError={setError}
            />
          </TabsContent>
          <TabsContent value="rebase" className="flex min-h-0 flex-col pt-2">
            <GitRebase
              collectionId={collectionId}
              snapshot={state}
              busy={busy}
              act={act}
              run={run}
              setError={setError}
            />
          </TabsContent>
          <TabsContent value="remotes" className="flex min-h-0 flex-col pt-2">
            <GitRemotes
              collectionId={collectionId}
              snapshot={state}
              busy={busy}
              act={act}
              run={run}
              setError={setError}
            />
          </TabsContent>
          <TabsContent value="stash" className="flex min-h-0 flex-col pt-2">
            <GitStash
              collectionId={collectionId}
              snapshot={state}
              busy={busy}
              act={act}
              run={run}
              setError={setError}
            />
          </TabsContent>
          <TabsContent value="tags" className="flex min-h-0 flex-col pt-2">
            <GitTags
              collectionId={collectionId}
              snapshot={state}
              busy={busy}
              act={act}
              run={run}
              setError={setError}
            />
          </TabsContent>
          <TabsContent value="conflicts" className="flex min-h-0 flex-col gap-2 pt-2">
            <p className="text-fg-muted">
              {t(conflicts.length > 0 ? "git-conflicts-help" : "git-conflicts-done")}
            </p>
            <div className="min-h-0 flex-1 overflow-auto">
              <Conflicts
                files={conflicts}
                busy={busy}
                onResolve={(path, resolution) =>
                  act(() => transport.gitResolve(collectionId, path, resolution))
                }
              />
            </div>
            {overview?.operation && (
              <div className="flex gap-2">
                <Button
                  variant="primary"
                  disabled={busy || conflicts.length > 0}
                  onClick={() => act(() => transport.gitContinue(collectionId))}
                >
                  {t("git-continue")}
                </Button>
                <Button variant="danger" disabled={busy} onClick={() => setAborting(true)}>
                  {t("git-abort")}
                </Button>
              </div>
            )}
          </TabsContent>
          <TabsContent value="undo" className="flex min-h-0 flex-col pt-2">
            <GitUndo
              collectionId={collectionId}
              snapshot={state}
              busy={busy}
              act={act}
              run={run}
              setError={setError}
            />
          </TabsContent>
          <TabsContent value="tools" className="flex min-h-0 flex-col pt-2">
            <GitTools
              collectionId={collectionId}
              snapshot={state}
              busy={busy}
              act={act}
              run={run}
              setError={setError}
            />
          </TabsContent>
        </Tabs>
      )}

      <DialogActions>
        <Button onClick={onClose}>{t("diagnostics-close")}</Button>
      </DialogActions>
      {aborting && (
        <ConfirmDialog
          title={t("git-abort")}
          confirm={t("git-abort-confirm")}
          onClose={() => setAborting(false)}
          onConfirm={() => act(() => transport.gitAbort(collectionId))}
        >
          {t("git-abort-warning")}
        </ConfirmDialog>
      )}
    </Dialog>
  );
}
