import { createSignal, For, onMount, Show } from "solid-js";
import type {
  BranchRow,
  CoreError,
  FileDiff,
  FileStatus,
  GitOverview,
  GraphPage,
} from "../bindings";
import { useApp } from "../context";
import { Dialog } from "../shell/Dialog";
import { GraphCell } from "./GitGraph";

const PAGE = 100;

/** Panneau Git en lecture seule (plan 21) : aperçu, changements, historique, branches. */
export function GitDialog(props: { collectionId: string; onClose(): void }) {
  const { i18n, transport } = useApp();
  const { t, error } = i18n;
  const [overview, setOverview] = createSignal<GitOverview>();
  const [files, setFiles] = createSignal<FileStatus[]>([]);
  const [graph, setGraph] = createSignal<GraphPage>({ commits: [], lanes: [] });
  const [selected, setSelected] = createSignal<string>();
  const [diff, setDiff] = createSignal<FileDiff[]>([]);
  const [branches, setBranches] = createSignal<BranchRow[]>([]);
  const [failure, setFailure] = createSignal<CoreError>();
  const [busy, setBusy] = createSignal(false);
  const [message, setMessage] = createSignal("");
  const [amend, setAmend] = createSignal(false);

  const load = () => {
    setBusy(true);
    setFailure(undefined);
    Promise.all([
      transport.gitOverview(props.collectionId),
      transport.gitStatus(props.collectionId),
      transport.gitGraph(props.collectionId, 0, PAGE),
      transport.gitBranches(props.collectionId),
    ])
      .then(([nextOverview, nextFiles, nextCommits, nextBranches]) => {
        setOverview(nextOverview);
        setFiles(nextFiles);
        setGraph(nextCommits);
        setBranches(nextBranches);
      })
      .catch((reason: CoreError) => setFailure(reason))
      .finally(() => setBusy(false));
  };
  onMount(load);
  const run = (action: () => Promise<GitOverview>) => {
    setBusy(true);
    setFailure(undefined);
    action()
      .then((info) => {
        setOverview(info);
        load();
      })
      .catch((reason: CoreError) => {
        setFailure(reason);
        setBusy(false);
      });
  };
  const stageAll = () =>
    run(() =>
      transport.gitStage(
        props.collectionId,
        files().map((file) => file.path),
      ),
    );
  const commit = () => run(() => transport.gitCommit(props.collectionId, message(), amend()));
  const fetch = () => run(() => transport.gitFetch(props.collectionId, null));
  const pull = () => run(() => transport.gitPull(props.collectionId, false, null));
  const push = () => run(() => transport.gitPush(props.collectionId, null, !overview()?.upstream));
  const stashPush = () => run(() => transport.gitStashPush(props.collectionId, message() || null));
  const stashPop = () => run(() => transport.gitStashPop(props.collectionId));
  const more = () => {
    const current = graph();
    setBusy(true);
    transport
      .gitGraph(props.collectionId, current.commits.length, PAGE)
      .then((page) =>
        setGraph({
          commits: [...current.commits, ...page.commits],
          lanes: [...current.lanes, ...page.lanes],
        }),
      )
      .catch((reason: CoreError) => setFailure(reason))
      .finally(() => setBusy(false));
  };
  const showDiff = (id: string) => {
    setSelected(id);
    setFailure(undefined);
    transport
      .gitCommitDiff(props.collectionId, id)
      .then(setDiff)
      .catch((reason: CoreError) => setFailure(reason));
  };
  const graphWidth = () =>
    graph().lanes.reduce((max: number, row: { width: number }) => Math.max(max, row.width), 1);
  const when = (seconds: number) => new Date(seconds * 1000).toLocaleString();

  return (
    <Dialog title={t("git-title")} onClose={props.onClose} busy={busy()} class="uf-dialog-wide">
      <Show when={failure()}>
        {(reason) => (
          <p class="uf-error" role="alert">
            {error(reason())}
          </p>
        )}
      </Show>
      <Show when={overview()}>
        {(info) => (
          <section class="uf-git-overview">
            <p>
              <strong>{t("git-branch")}</strong> {info().branch ?? "—"}
              {info().upstream ? ` → ${info().upstream}` : ""}
            </p>
            <p class="uf-muted">
              {t("git-ahead", { count: info().ahead })} ·{" "}
              {t("git-behind", { count: info().behind })} ·{" "}
              {t("git-dirty", { count: info().dirtyCount })}
            </p>
            <Show when={info().operation}>
              {(op) => <p>{t("git-operation", { name: op() })}</p>}
            </Show>
            <Show when={info().lastCommit}>
              {(last) => (
                <p>
                  <strong>{t("git-last-commit")}</strong> {last().short} {last().message}
                </p>
              )}
            </Show>
          </section>
        )}
      </Show>
      <button type="button" onClick={load}>
        {t("git-refresh")}
      </button>
      <h3>{t("git-files")}</h3>
      <Show when={files().length !== 0} fallback={<p class="uf-muted">{t("git-no-changes")}</p>}>
        <table class="uf-history-table">
          <thead>
            <tr>
              <th scope="col">{t("git-state")}</th>
              <th scope="col">{t("git-path")}</th>
            </tr>
          </thead>
          <tbody>
            <For each={files()}>
              {(file) => (
                <tr>
                  <td>
                    {file.index}
                    {file.worktree}
                  </td>
                  <td>{file.path}</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </Show>
      <div class="uf-git-actions">
        <button type="button" disabled={busy()} onClick={stageAll}>
          {t("git-stage-all")}
        </button>
        <label class="uf-request-field">
          <span>{t("git-commit-message")}</span>
          <input
            type="text"
            value={message()}
            onInput={(event) => setMessage(event.currentTarget.value)}
          />
        </label>
        <label class="uf-check">
          <input
            type="checkbox"
            checked={amend()}
            onChange={(event) => setAmend(event.currentTarget.checked)}
          />
          <span>{t("git-amend")}</span>
        </label>
        <button type="button" class="uf-primary" disabled={busy()} onClick={commit}>
          {t("git-commit")}
        </button>
        <button type="button" disabled={busy()} onClick={fetch}>
          {t("git-fetch")}
        </button>
        <button type="button" disabled={busy()} onClick={pull}>
          {t("git-pull")}
        </button>
        <button type="button" disabled={busy()} onClick={push}>
          {t("git-push")}
        </button>
        <button type="button" disabled={busy()} onClick={stashPush}>
          {t("git-stash")}
        </button>
        <button type="button" disabled={busy()} onClick={stashPop}>
          {t("git-stash-pop")}
        </button>
      </div>
      <h3>{t("git-history")}</h3>
      <Show
        when={graph().commits.length !== 0}
        fallback={<p class="uf-muted">{t("git-no-commits")}</p>}
      >
        <ul class="uf-git-history">
          <For each={graph().commits}>
            {(commit, index) => (
              <li classList={{ "uf-history-selected": selected() === commit.id }}>
                <GraphCell row={graph().lanes[index()]!} width={graphWidth()} />
                <button
                  type="button"
                  class="uf-link"
                  aria-label={t("git-show-commit", { id: commit.short })}
                  onClick={() => showDiff(commit.id)}
                >
                  <code>{commit.short}</code>
                </button>{" "}
                <For each={commit.refs}>{(name) => <span class="uf-git-ref">{name}</span>}</For>{" "}
                {commit.message}
                <span class="uf-muted">
                  {" "}
                  — {commit.author}, {when(commit.date ?? 0)}
                </span>
              </li>
            )}
          </For>
        </ul>
        <Show when={graph().commits.length % PAGE === 0}>
          <button type="button" disabled={busy()} onClick={more}>
            {t("git-more")}
          </button>
        </Show>
      </Show>
      <Show when={selected()}>
        <section class="uf-git-diff" aria-label={t("git-diff")}>
          <h3>{t("git-diff")}</h3>
          <Show when={diff().length !== 0} fallback={<p class="uf-muted">{t("git-diff-empty")}</p>}>
            <For each={diff()}>
              {(file) => (
                <details open={diff().length < 10}>
                  <summary>
                    {file.status} {file.oldPath ? `${file.oldPath} → ` : ""}
                    {file.path}{" "}
                    <span class="uf-muted">
                      +{file.additions} −{file.deletions}
                    </span>
                  </summary>
                  <Show when={!file.binary} fallback={<p class="uf-muted">{t("git-binary")}</p>}>
                    <pre class="uf-response-body" data-zone="output" tabIndex={0}>
                      <For each={file.patch.split("\n")}>
                        {(line) => (
                          <span
                            classList={{
                              "uf-diff-add": line.startsWith("+") && !line.startsWith("+++"),
                              "uf-diff-del": line.startsWith("-") && !line.startsWith("---"),
                            }}
                          >
                            {line}
                            {"\n"}
                          </span>
                        )}
                      </For>
                    </pre>
                  </Show>
                </details>
              )}
            </For>
          </Show>
        </section>
      </Show>
      <h3>{t("git-branches")}</h3>
      <ul class="uf-git-branches">
        <For each={branches()}>
          {(branch) => (
            <li>
              {branch.current ? "●" : "○"} {branch.name}
              {branch.upstream ? ` → ${branch.upstream}` : ""}
              {branch.ahead > 0 || branch.behind > 0
                ? ` (${branch.ahead} ↑ / ${branch.behind} ↓)`
                : ""}
            </li>
          )}
        </For>
      </ul>
      <div class="uf-dialog-actions">
        <button type="button" onClick={props.onClose}>
          {t("collection-cancel")}
        </button>
      </div>
    </Dialog>
  );
}
