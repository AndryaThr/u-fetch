import { useCallback, useEffect, useState } from "react";
import type { BranchRow, FileDiff, FileStatus, GitOverview, GraphPage } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";
import { GraphCell } from "./GitGraph";

const PAGE = 100;
const section =
  "flex flex-col gap-2 border-b border-border py-3 first:pt-0 last:border-b-0 last:pb-0";

interface Snapshot {
  overview: GitOverview;
  files: FileStatus[];
  graph: GraphPage;
  branches: BranchRow[];
}

/** Dépôt Git de la collection : état, commit, échanges, graphe et diffs (plan 21). */
export function GitDialog({ collectionId, onClose }: { collectionId: string; onClose(): void }) {
  const { i18n, transport, language } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const [state, setState] = useState<Snapshot>();
  const [message, setMessage] = useState("");
  const [amend, setAmend] = useState(false);
  const [selected, setSelected] = useState<string>();
  const [diff, setDiff] = useState<readonly FileDiff[]>();

  const read = useCallback(async (): Promise<Snapshot> => {
    const [overview, files, graph, branches] = await Promise.all([
      transport.gitOverview(collectionId),
      transport.gitStatus(collectionId),
      transport.gitGraph(collectionId, 0, PAGE),
      transport.gitBranches(collectionId),
    ]);
    return { overview, files, graph, branches };
  }, [transport, collectionId]);
  useEffect(() => void read().then(setState, setError), [read, setError]);

  /** Lance une commande puis relit tout : elle peut changer fichiers et commits. */
  const act = (action: () => Promise<unknown>) =>
    run(async () => {
      try {
        await action();
      } finally {
        setState(await read());
      }
    });
  const button = (id: string, action: () => Promise<unknown>) => (
    <Button key={id} disabled={busy} onClick={() => act(action)}>
      {t(id)}
    </Button>
  );
  const { overview, files = [], graph, branches = [] } = state ?? {};
  const commits = graph?.commits ?? [];
  const lanes = graph?.lanes ?? [];
  const width = lanes.reduce((max, row) => Math.max(max, row.width), 1);

  return (
    <Dialog
      title={t("git-title")}
      className="top-[6vh] h-[86vh] max-h-[86vh] w-[min(1080px,94vw)]"
      onClose={onClose}
    >
      <ErrorText error={error} />
      <div className="flex min-h-0 flex-1 gap-3">
        <div className="flex w-80 shrink-0 flex-col overflow-auto border-r border-border pr-3">
          {overview && (
            <section className={section}>
              <p className="flex items-center gap-2 font-semibold">
                <Icon name="git.branch" label={t("git-branch")} />
                {[overview.branch ?? "—", overview.upstream].filter(Boolean).join(" → ")}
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
              <div className="flex flex-wrap gap-2">
                {button("git-fetch", () => transport.gitFetch(collectionId, null))}
                {button("git-pull", () => transport.gitPull(collectionId, false, null))}
                {button("git-push", () =>
                  transport.gitPush(collectionId, null, !overview.upstream),
                )}
                <Button variant="ghost" disabled={busy} onClick={() => run(read)}>
                  {t("git-refresh")}
                </Button>
              </div>
            </section>
          )}
          <section className={section}>
            <h3 className="font-semibold">{t("git-files")}</h3>
            {state && files.length === 0 && <p className="text-fg-muted">{t("git-no-changes")}</p>}
            <ul className="max-h-60 overflow-auto">
              {files.map((file) => (
                <li key={file.path} className="flex gap-2">
                  <code className="w-6 shrink-0 text-accent">{`${file.index}${file.worktree}`}</code>
                  <span className="truncate" title={file.path}>
                    {file.path}
                  </span>
                </li>
              ))}
            </ul>
            <Input
              aria-label={t("git-commit-message")}
              placeholder={t("git-commit-message")}
              value={message}
              onChange={(e) => setMessage(e.target.value)}
            />
            <label className="flex items-center gap-2">
              <input type="checkbox" checked={amend} onChange={(e) => setAmend(e.target.checked)} />
              {t("git-amend")}
            </label>
            <div className="flex flex-wrap gap-2">
              {button("git-stage-all", () =>
                transport.gitStage(
                  collectionId,
                  files.map((file) => file.path),
                ),
              )}
              <Button
                variant="primary"
                disabled={busy || (!message.trim() && !amend)}
                onClick={() =>
                  act(async () => {
                    await transport.gitCommit(collectionId, message, amend);
                    setMessage("");
                    setAmend(false);
                  })
                }
              >
                {t("git-commit")}
              </Button>
              {button("git-stash", () => transport.gitStashPush(collectionId, message || null))}
              {button("git-stash-pop", () => transport.gitStashPop(collectionId))}
            </div>
          </section>
          <section className={section}>
            <h3 className="font-semibold">{t("git-branches")}</h3>
            <ul>
              {branches.map((branch) => (
                <li
                  key={branch.name}
                  className={cn("truncate", branch.current ? "font-semibold" : "text-fg-muted")}
                >
                  {[branch.name, branch.upstream].filter(Boolean).join(" → ")}
                  {(branch.ahead > 0 || branch.behind > 0) &&
                    ` (${branch.ahead} ↑ / ${branch.behind} ↓)`}
                </li>
              ))}
            </ul>
          </section>
        </div>
        <div className="flex min-w-0 flex-1 flex-col">
          <section className={cn(section, "min-h-0 flex-1")}>
            <h3 className="font-semibold">{t("git-history")}</h3>
            {state && commits.length === 0 && (
              <p className="text-fg-muted">{t("git-no-commits")}</p>
            )}
            <ul className="min-h-0 flex-1 overflow-auto">
              {commits.map((commit, index) => (
                <li key={commit.id}>
                  <button
                    type="button"
                    aria-label={t("git-show-commit", { id: commit.short })}
                    aria-pressed={selected === commit.id}
                    title={`${commit.author}, ${new Date((commit.date ?? 0) * 1000).toLocaleString(language)}`}
                    className="flex h-7 w-full cursor-pointer items-center gap-2 rounded-sm text-left hover:bg-bg-hover aria-pressed:bg-bg-selected"
                    onClick={() => {
                      setSelected(commit.id);
                      setDiff(undefined);
                      void run(async () =>
                        setDiff(await transport.gitCommitDiff(collectionId, commit.id)),
                      );
                    }}
                  >
                    {lanes[index] && <GraphCell row={lanes[index]} width={width} />}
                    <code className="text-fg-muted">{commit.short}</code>
                    {commit.refs.map((ref) => (
                      <span
                        key={ref}
                        className="shrink-0 rounded-full border border-border px-2 text-accent"
                      >
                        {ref}
                      </span>
                    ))}
                    <span className="truncate">{commit.message}</span>
                  </button>
                </li>
              ))}
              {commits.length > 0 && commits.length % PAGE === 0 && (
                <li>
                  <Button
                    disabled={busy}
                    onClick={() =>
                      run(async () => {
                        const page = await transport.gitGraph(collectionId, commits.length, PAGE);
                        setState((s) =>
                          s
                            ? {
                                ...s,
                                graph: {
                                  commits: [...s.graph.commits, ...page.commits],
                                  lanes: [...s.graph.lanes, ...page.lanes],
                                },
                              }
                            : s,
                        );
                      })
                    }
                  >
                    {t("git-more")}
                  </Button>
                </li>
              )}
            </ul>
          </section>
          {diff && (
            <section
              aria-label={t("git-diff")}
              className={cn(section, "min-h-0 flex-1 overflow-auto")}
            >
              {diff.length === 0 && <p className="text-fg-muted">{t("git-diff-empty")}</p>}
              {diff.map((file) => (
                <Diff key={file.path} file={file} open={diff.length < 10} />
              ))}
            </section>
          )}
        </div>
      </div>
      <DialogActions>
        <Button onClick={onClose}>{t("diagnostics-close")}</Button>
      </DialogActions>
    </Dialog>
  );
}

function Diff({ file, open }: { file: FileDiff; open: boolean }) {
  const { t } = useApp().i18n;
  return (
    <details open={open}>
      <summary className="cursor-pointer">
        {`${file.status} ${file.oldPath ? `${file.oldPath} → ` : ""}${file.path} `}
        <span className="text-fg-muted">{`+${file.additions} −${file.deletions}`}</span>
      </summary>
      {file.binary ? (
        <p className="text-fg-muted">{t("git-binary")}</p>
      ) : (
        <pre data-zone="output" tabIndex={0} className="overflow-x-auto p-2 font-output">
          {file.patch.split("\n").map((line, index) => (
            <span
              key={index}
              className={cn(
                "block min-h-[1lh]",
                /^\+(?!\+\+)/.test(line) && "text-success",
                /^-(?!--)/.test(line) && "text-danger",
              )}
            >
              {line}
            </span>
          ))}
        </pre>
      )}
    </details>
  );
}
