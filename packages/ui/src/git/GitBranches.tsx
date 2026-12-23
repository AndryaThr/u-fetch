import { useState } from "react";
import type { ItemDiff } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input, Select } from "../ui/field";
import { ConfirmDialog } from "../ui/notice";
import { ItemDiffs } from "./Changes";
import type { GitPanelProps } from "./GitShared";

/** Branches : créer depuis un commit, renommer, supprimer, suivi, rebase, comparer (plan 37). */
export function GitBranches({ collectionId, snapshot, busy, act, run }: GitPanelProps) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [name, setName] = useState("");
  const [start, setStart] = useState("");
  const [remote, setRemote] = useState("");
  const [renaming, setRenaming] = useState<{ old: string; value: string }>();
  const [deleting, setDeleting] = useState<{ name: string; count: number }>();
  const [remoteDelete, setRemoteDelete] = useState<string>();
  const [rebasing, setRebasing] = useState<string>();
  const [upstream, setUpstream] = useState<{ branch: string; value: string }>();
  const [comparison, setComparison] = useState<{ title: string; items: ItemDiff[] }>();

  const remoteName =
    snapshot.remotes.find((row) => row.name === remote)?.name ??
    snapshot.remotes[0]?.name ??
    "origin";

  const create = () => {
    const branchName = name.trim();
    if (!branchName) return;
    const from = start.trim() || "HEAD";
    act(async () => {
      await transport.gitBranchAt(collectionId, branchName, from);
      setName("");
      setStart("");
    });
  };

  const compare = (branchName: string) => {
    setComparison(undefined);
    void run(async () =>
      setComparison({
        title: t("git-diff-branch", { from: "HEAD", to: branchName }),
        items: await transport.gitCompare(collectionId, "HEAD", branchName),
      }),
    );
  };

  const askDelete = (branchName: string) =>
    void run(async () => {
      const count = await transport.gitBranchUnmerged(collectionId, branchName);
      setDeleting({ name: branchName, count });
    });

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto">
      <section aria-label={t("git-new-branch")} className="flex flex-wrap items-end gap-2">
        <datalist id="git-branch-starts">
          {snapshot.branches.map((branch) => (
            <option key={branch.name} value={branch.name} />
          ))}
          {snapshot.graph.commits.slice(0, 50).map((commit) => (
            <option key={commit.id} value={commit.short} label={commit.message} />
          ))}
        </datalist>
        <label className="flex flex-col gap-1">
          <span className="text-fg-muted">{t("git-branch-name")}</span>
          <Input
            aria-label={t("git-branch-name")}
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
        </label>
        <label className="flex flex-col gap-1">
          <span className="text-fg-muted">{t("git-branch-start")}</span>
          <Input
            aria-label={t("git-branch-start")}
            list="git-branch-starts"
            value={start}
            onChange={(event) => setStart(event.target.value)}
          />
        </label>
        <Button variant="primary" disabled={busy || !name.trim()} onClick={create}>
          {t("git-branch-create")}
        </Button>
        {snapshot.remotes.length > 0 && (
          <label className="flex flex-col gap-1">
            <span className="text-fg-muted">{t("git-remote-choice")}</span>
            <Select
              aria-label={t("git-remote-choice")}
              value={remoteName}
              onChange={(event) => setRemote(event.target.value)}
            >
              {snapshot.remotes.map((row) => (
                <option key={row.name} value={row.name}>
                  {row.name}
                </option>
              ))}
            </Select>
          </label>
        )}
      </section>

      {snapshot.branches.length === 0 && <p className="text-fg-muted">{t("git-branch-none")}</p>}

      <ul className="flex flex-col gap-2">
        {snapshot.branches.map((branch) => (
          <li key={branch.name} className="flex flex-col gap-1 border-t border-border pt-2">
            <p
              className={cn(
                "flex flex-wrap items-center gap-2 font-semibold",
                branch.current ? "" : "text-fg-muted",
              )}
            >
              <span>{branch.name}</span>
              {branch.upstream && <span className="text-fg-muted">→ {branch.upstream}</span>}
              {(branch.ahead > 0 || branch.behind > 0) && (
                <span className="text-fg-muted">
                  {t("git-ahead", { count: branch.ahead })} ·{" "}
                  {t("git-behind", { count: branch.behind })}
                </span>
              )}
            </p>
            <div className="flex flex-wrap gap-1">
              {!branch.current && (
                <>
                  <Button
                    variant="ghost"
                    disabled={busy}
                    aria-label={t("git-compare-branch", { name: branch.name })}
                    onClick={() => compare(branch.name)}
                  >
                    {t("git-compare")}
                  </Button>
                  <Button
                    variant="ghost"
                    disabled={busy}
                    aria-label={t("git-merge-branch", { name: branch.name })}
                    onClick={() => act(() => transport.gitMerge(collectionId, branch.name, false))}
                  >
                    {t("git-merge")}
                  </Button>
                  <Button
                    variant="ghost"
                    disabled={busy}
                    aria-label={t("git-switch-branch", { name: branch.name })}
                    onClick={() => act(() => transport.gitSwitch(collectionId, branch.name))}
                  >
                    {t("git-switch")}
                  </Button>
                  <Button variant="ghost" disabled={busy} onClick={() => setRebasing(branch.name)}>
                    {t("git-branch-rebase")}
                  </Button>
                </>
              )}
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => setRenaming({ old: branch.name, value: branch.name })}
              >
                {t("git-branch-rename")}
              </Button>
              {!branch.current && (
                <Button variant="ghost" disabled={busy} onClick={() => askDelete(branch.name)}>
                  {t("git-branch-delete")}
                </Button>
              )}
              {snapshot.remotes.length > 0 && (
                <Button
                  variant="ghost"
                  disabled={busy}
                  onClick={() => setRemoteDelete(branch.name)}
                >
                  {t("git-branch-delete-remote")}
                </Button>
              )}
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => setUpstream({ branch: branch.name, value: "" })}
              >
                {t("git-branch-upstream")}
              </Button>
            </div>
          </li>
        ))}
      </ul>

      {comparison && (
        <section aria-label={comparison.title} className="border-t border-border pt-2">
          <h3 className="font-semibold">{comparison.title}</h3>
          <ItemDiffs items={comparison.items} />
        </section>
      )}

      {renaming && (
        <Dialog title={t("git-branch-rename-confirm")} onClose={() => setRenaming(undefined)}>
          <label className="flex flex-col gap-1">
            <span className="text-fg-muted">
              {t("git-branch-rename-label", { name: renaming.old })}
            </span>
            <Input
              aria-label={t("git-branch-rename-label", { name: renaming.old })}
              value={renaming.value}
              onChange={(event) => setRenaming({ ...renaming, value: event.target.value })}
            />
          </label>
          <DialogActions>
            <Button onClick={() => setRenaming(undefined)}>{t("collection-cancel")}</Button>
            <Button
              variant="primary"
              disabled={busy || !renaming.value.trim()}
              onClick={() => {
                const pending = renaming;
                setRenaming(undefined);
                act(() =>
                  transport.gitBranchRename(collectionId, pending.old, pending.value.trim()),
                );
              }}
            >
              {t("git-branch-rename")}
            </Button>
          </DialogActions>
        </Dialog>
      )}

      {deleting && (
        <ConfirmDialog
          title={t("git-branch-delete-confirm", { name: deleting.name })}
          confirm={t(deleting.count > 0 ? "git-branch-delete-force" : "git-branch-delete")}
          onClose={() => setDeleting(undefined)}
          onConfirm={() => {
            const pending = deleting;
            act(() => transport.gitBranchDelete(collectionId, pending.name, pending.count > 0));
          }}
        >
          {deleting.count > 0
            ? t("git-branch-delete-warning", { count: deleting.count, name: deleting.name })
            : t("git-branch-delete-safe", { name: deleting.name })}
        </ConfirmDialog>
      )}

      {remoteDelete && (
        <ConfirmDialog
          title={t("git-branch-delete-remote-confirm", {
            name: remoteDelete,
            remote: remoteName,
          })}
          confirm={t("git-branch-delete-remote")}
          onClose={() => setRemoteDelete(undefined)}
          onConfirm={() =>
            act(() => transport.gitBranchDeleteRemote(collectionId, remoteName, remoteDelete))
          }
        >
          {t("git-branch-delete-remote-warning")}
        </ConfirmDialog>
      )}

      {rebasing && (
        <ConfirmDialog
          title={t("git-branch-rebase-confirm", { name: rebasing })}
          confirm={t("git-rebase-run")}
          onClose={() => setRebasing(undefined)}
          onConfirm={() => act(() => transport.gitRebase(collectionId, rebasing))}
        >
          {t("git-branch-rebase-warning")}
        </ConfirmDialog>
      )}

      {upstream && (
        <Dialog
          title={t("git-branch-upstream-confirm", { name: upstream.branch })}
          onClose={() => setUpstream(undefined)}
        >
          <datalist id="git-remote-branch-list">
            {snapshot.remoteBranches.map((name) => (
              <option key={name} value={name} />
            ))}
          </datalist>
          <label className="flex flex-col gap-1">
            <span className="text-fg-muted">{t("git-branch-upstream-label")}</span>
            <Input
              aria-label={t("git-branch-upstream-label")}
              list="git-remote-branch-list"
              value={upstream.value}
              onChange={(event) => setUpstream({ ...upstream, value: event.target.value })}
            />
          </label>
          <DialogActions>
            <Button onClick={() => setUpstream(undefined)}>{t("collection-cancel")}</Button>
            <Button
              disabled={busy}
              onClick={() => {
                const pending = upstream;
                setUpstream(undefined);
                act(() => transport.gitSetUpstream(collectionId, pending.branch, null));
              }}
            >
              {t("git-branch-upstream-unset")}
            </Button>
            <Button
              variant="primary"
              disabled={busy || !upstream.value.trim()}
              onClick={() => {
                const pending = upstream;
                setUpstream(undefined);
                act(() =>
                  transport.gitSetUpstream(collectionId, pending.branch, pending.value.trim()),
                );
              }}
            >
              {t("git-branch-upstream-apply")}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </div>
  );
}
