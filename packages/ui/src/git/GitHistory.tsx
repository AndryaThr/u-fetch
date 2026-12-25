import { useState } from "react";
import type { CommitRow, ItemDiff, LaneRow, ResetMode, RestorePreview } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input } from "../ui/field";
import { ConfirmDialog } from "../ui/notice";
import { Split } from "../ui/split";
import { ItemDiffs } from "./Changes";
import { GraphCell } from "./GitGraph";
import type { GitPanelProps, GitSnapshot } from "./GitShared";
import { PreviewSummary } from "./GitShared";

const PAGE = 100;

interface Here {
  kind: "branch" | "tag";
  name: string;
  message: string;
  commit: string;
}

interface ResetAsk {
  mode: ResetMode;
  commit: CommitRow;
  preview: RestorePreview;
}

/** Historique : diff sémantique, comparaison, actions sur un commit et reset (plan 37). */
export function GitHistory({ collectionId, snapshot, busy, act, run }: GitPanelProps) {
  const { i18n, transport, language } = useApp();
  const { t } = i18n;
  const [selected, setSelected] = useState<CommitRow>();
  const [diff, setDiff] = useState<{ title: string; items: readonly ItemDiff[] }>();
  const [copied, setCopied] = useState(false);
  const [forgeMissing, setForgeMissing] = useState(false);
  const [here, setHere] = useState<Here>();
  const [resetAsk, setResetAsk] = useState<ResetAsk>();
  const [from, setFrom] = useState("HEAD");
  const [to, setTo] = useState("");
  const [more, setMore] = useState<{
    base: GitSnapshot["graph"];
    commits: CommitRow[];
    lanes: LaneRow[];
  }>();

  // Une page supplémentaire n'est valable que pour le graphe dont elle est issue.
  const extra = more && more.base === snapshot.graph ? more : undefined;
  const commits = extra?.commits ?? snapshot.graph.commits;
  const lanes = extra?.lanes ?? snapshot.graph.lanes;
  const width = lanes.reduce((max, row) => Math.max(max, row.width), 1);

  const showCommit = (commit: CommitRow) => {
    setSelected(commit);
    setCopied(false);
    setForgeMissing(false);
    setDiff(undefined);
    void run(async () =>
      setDiff({
        title: t("git-diff-commit", { id: commit.short }),
        items: await transport.gitCommitDiff(collectionId, commit.id),
      }),
    );
  };

  const showCompare = () => {
    const base = from.trim();
    if (!base) return;
    const target = to.trim();
    setDiff(undefined);
    void run(async () =>
      setDiff({
        title: t("git-diff-compare", {
          from: base,
          to: target || t("git-compare-working"),
        }),
        items: await transport.gitCompare(collectionId, base, target || null),
      }),
    );
  };

  const copy = () => {
    if (!selected) return;
    navigator.clipboard.writeText(selected.id).then(
      () => setCopied(true),
      () => setCopied(false),
    );
  };

  const openForge = () => {
    if (!selected) return;
    void run(async () => {
      const url = await transport.gitCommitUrl(collectionId, selected.id);
      if (url) await transport.openExternal(url);
      else setForgeMissing(true);
    });
  };

  const askReset = (mode: ResetMode) => {
    if (!selected) return;
    void run(async () =>
      setResetAsk({
        mode,
        commit: selected,
        preview: await transport.gitResetPreview(collectionId, selected.id),
      }),
    );
  };

  const loadMore = () =>
    void run(async () => {
      const page = await transport.gitGraph(collectionId, commits.length, PAGE);
      setMore({
        base: snapshot.graph,
        commits: [...commits, ...page.commits],
        lanes: [...lanes, ...page.lanes],
      });
    });

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2">
      <form
        className="flex flex-wrap items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          showCompare();
        }}
      >
        <datalist id="git-compare-refs">
          {snapshot.branches.map((branch) => (
            <option key={branch.name} value={branch.name} />
          ))}
          {commits.map((commit) => (
            <option key={commit.id} value={commit.short} label={commit.message} />
          ))}
        </datalist>
        <label className="flex flex-col gap-1">
          <span className="text-fg-muted">{t("git-compare-from")}</span>
          <Input
            aria-label={t("git-compare-from")}
            list="git-compare-refs"
            value={from}
            onChange={(event) => setFrom(event.target.value)}
          />
        </label>
        <label className="flex flex-col gap-1">
          <span className="text-fg-muted">{t("git-compare-to")}</span>
          <Input
            aria-label={t("git-compare-to")}
            list="git-compare-refs"
            value={to}
            onChange={(event) => setTo(event.target.value)}
          />
        </label>
        <Button type="submit" disabled={busy || !from.trim()}>
          {t("git-compare-run")}
        </Button>
      </form>

      <Split id="git-history" size={384}>
        <section
          aria-label={t("git-history")}
          className="flex min-w-0 flex-1 flex-col overflow-auto pr-2"
        >
          {snapshot.graph.commits.length === 0 && (
            <p className="text-fg-muted">{t("git-no-commits")}</p>
          )}
          <ul className="flex flex-col">
            {commits.map((commit, index) => (
              <li key={commit.id}>
                <button
                  type="button"
                  aria-label={t("git-show-commit", { id: commit.short })}
                  aria-pressed={selected?.id === commit.id}
                  title={`${commit.author}, ${new Date((commit.date ?? 0) * 1000).toLocaleString(language)}`}
                  className="flex h-7 w-full cursor-pointer items-center gap-2 rounded-sm text-left hover:bg-bg-hover aria-pressed:bg-bg-selected"
                  onClick={() => showCommit(commit)}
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
          </ul>
          {commits.length > 0 && commits.length % PAGE === 0 && (
            <Button disabled={busy} onClick={loadMore}>
              {t("git-more")}
            </Button>
          )}
        </section>

        <section className="flex min-h-0 min-w-0 flex-1 flex-col gap-2 overflow-auto pl-3">
          {selected && (
            <div
              aria-label={t("git-commit-actions", { id: selected.short })}
              role="group"
              className="flex flex-col gap-2 rounded-md border border-border p-2"
            >
              <p className="flex flex-wrap items-center gap-2">
                <code className="break-all">{selected.id}</code>
                {copied && <span role="status">{t("git-copied")}</span>}
              </p>
              <div className="flex flex-wrap gap-1">
                <Button onClick={copy}>{t("git-copy-hash")}</Button>
                <Button onClick={openForge}>{t("git-open-forge")}</Button>
                <Button
                  disabled={busy}
                  onClick={() => act(() => transport.gitCheckout(collectionId, selected.id))}
                >
                  {t("git-checkout-detached")}
                </Button>
                <Button
                  disabled={busy}
                  onClick={() =>
                    setHere({ kind: "branch", name: "", message: "", commit: selected.id })
                  }
                >
                  {t("git-branch-here")}
                </Button>
                <Button
                  disabled={busy}
                  onClick={() =>
                    setHere({ kind: "tag", name: "", message: "", commit: selected.id })
                  }
                >
                  {t("git-tag-here")}
                </Button>
                <Button
                  disabled={busy}
                  onClick={() => act(() => transport.gitCherryPick(collectionId, selected.id))}
                >
                  {t("git-cherry-pick")}
                </Button>
                <Button
                  disabled={busy}
                  onClick={() => act(() => transport.gitRevert(collectionId, selected.id))}
                >
                  {t("git-revert")}
                </Button>
              </div>
              <div className="flex flex-wrap gap-1">
                {(["soft", "mixed", "hard"] as const).map((mode) => (
                  <Button
                    key={mode}
                    variant={mode === "hard" ? "danger" : "outline"}
                    disabled={busy}
                    onClick={() => askReset(mode)}
                  >
                    {t(`git-reset-${mode}`)}
                  </Button>
                ))}
              </div>
              {forgeMissing && <p className="text-fg-muted">{t("git-forge-unavailable")}</p>}
            </div>
          )}
          {diff && (
            <div className="min-w-0">
              <h3 className="font-semibold">{diff.title}</h3>
              <ItemDiffs items={diff.items} />
            </div>
          )}
          {!diff && !selected && <p className="text-fg-muted">{t("git-select-hint")}</p>}
        </section>
      </Split>

      {here && (
        <Dialog
          title={here.kind === "branch" ? t("git-branch-here") : t("git-tag-here")}
          onClose={() => setHere(undefined)}
        >
          <label className="flex flex-col gap-1">
            <span className="text-fg-muted">
              {t(here.kind === "branch" ? "git-branch-here-label" : "git-tag-here-label")}
            </span>
            <Input
              aria-label={t(
                here.kind === "branch" ? "git-branch-here-label" : "git-tag-here-label",
              )}
              value={here.name}
              onChange={(event) => setHere({ ...here, name: event.target.value })}
            />
          </label>
          {here.kind === "tag" && (
            <label className="flex flex-col gap-1">
              <span className="text-fg-muted">{t("git-tag-here-message")}</span>
              <Input
                aria-label={t("git-tag-here-message")}
                value={here.message}
                onChange={(event) => setHere({ ...here, message: event.target.value })}
              />
            </label>
          )}
          <DialogActions>
            <Button onClick={() => setHere(undefined)}>{t("collection-cancel")}</Button>
            <Button
              variant="primary"
              disabled={busy || !here.name.trim()}
              onClick={() => {
                const pending = here;
                setHere(undefined);
                if (pending.kind === "branch") {
                  act(() =>
                    transport.gitBranchAt(collectionId, pending.name.trim(), pending.commit),
                  );
                } else {
                  act(() =>
                    transport.gitTagCreate(
                      collectionId,
                      pending.name.trim(),
                      pending.message.trim() || null,
                      pending.commit,
                    ),
                  );
                }
              }}
            >
              {t(here.kind === "branch" ? "git-branch-here-confirm" : "git-tag-here-confirm")}
            </Button>
          </DialogActions>
        </Dialog>
      )}

      {resetAsk && (
        <ConfirmDialog
          title={t("git-reset-confirm", {
            mode: resetAsk.mode,
            id: resetAsk.commit.short,
          })}
          confirm={t(`git-reset-${resetAsk.mode}`)}
          onClose={() => setResetAsk(undefined)}
          onConfirm={() =>
            act(() => transport.gitReset(collectionId, resetAsk.commit.id, resetAsk.mode))
          }
        >
          <span className="block">{t(`git-reset-desc-${resetAsk.mode}`)}</span>
          (<PreviewSummary preview={resetAsk.preview} />)
        </ConfirmDialog>
      )}
    </div>
  );
}
