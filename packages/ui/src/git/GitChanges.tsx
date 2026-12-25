import { useState } from "react";
import type { FilePatch } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Input, Select, Textarea } from "../ui/field";
import { Split } from "../ui/split";
import type { GitPanelProps } from "./GitShared";
import { GitSecrets } from "./GitSecrets";

const TYPES = [
  "feat",
  "fix",
  "docs",
  "style",
  "refactor",
  "perf",
  "test",
  "build",
  "ci",
  "chore",
  "revert",
] as const;

/** Changements : indexation par bloc et par ligne, commit signé, aide Conventional Commits (plan 37). */
export function GitChanges({ collectionId, snapshot, busy, act, run, setError }: GitPanelProps) {
  const { i18n, settings, transport } = useApp();
  const { t } = i18n;
  const { files, overview, remotes } = snapshot;
  const [file, setFile] = useState<string>();
  const [staged, setStaged] = useState(false);
  const [patch, setPatch] = useState<FilePatch>();
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [message, setMessage] = useState("");
  const [amend, setAmend] = useState(false);
  const [signOff, setSignOff] = useState(false);
  const [ccType, setCcType] = useState("feat");
  const [ccScope, setCcScope] = useState("");
  const [ccDescription, setCcDescription] = useState("");
  const [ccBreaking, setCcBreaking] = useState(false);

  const load = async (path: string, viewStaged: boolean) =>
    transport.gitFileDiff(collectionId, path, viewStaged);

  /** Ouvre le diff d'un fichier ; un échec laisse la vue précédente intacte. */
  const open = (path: string, viewStaged: boolean) => {
    setFile(path);
    setStaged(viewStaged);
    setSelected(new Set());
    setPatch(undefined);
    void run(async () => setPatch(await load(path, viewStaged)));
  };

  /** Applique une action à l'index puis relit le diff ouvert. */
  const changeIndex = (action: () => Promise<unknown>) => {
    if (!file) return;
    act(async () => {
      await action();
      setSelected(new Set());
      setPatch(await load(file, staged));
    });
  };

  const toggle = (id: number) =>
    setSelected((all) => {
      const next = new Set(all);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const commit = () =>
    act(async () => {
      await transport.gitCommit(collectionId, message, amend, signOff);
      setMessage("");
      setAmend(false);
      setSignOff(false);
      setFile(undefined);
      setPatch(undefined);
      setSelected(new Set());
      if (settings.get<boolean>("git.syncAfterCommit") && remotes.length > 0) {
        // Un commit déjà fait n'est pas perdu si la synchronisation échoue.
        if (overview.upstream) await transport.gitPull(collectionId, null);
        await transport.gitPush(collectionId, null, !overview.upstream);
      }
    });

  const indexed = files
    .filter((row) => row.index !== "?" && row.index !== " ")
    .map((row) => row.path);
  const applyConventional = () => {
    const scope = ccScope.trim() ? `(${ccScope.trim()})` : "";
    const mark = ccBreaking ? "!" : "";
    setMessage(`${ccType}${scope}${mark}: ${ccDescription.trim()}`);
  };

  const selectable = (hunk: FilePatch["hunks"][number]) =>
    hunk.lines.filter((line) => line.kind === "add" || line.kind === "del").map((line) => line.id);

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <Split id="git-changes" size={288}>
        <section
          aria-label={t("git-files")}
          className="flex min-w-0 flex-1 flex-col gap-2 overflow-auto pr-3"
        >
          {files.length === 0 && <p className="text-fg-muted">{t("git-no-changes")}</p>}
          <ul className="flex flex-col gap-0.5">
            {files.map((row) => (
              <li key={row.path}>
                <button
                  type="button"
                  aria-pressed={file === row.path}
                  className="flex w-full cursor-pointer items-center gap-2 rounded-sm px-1 py-0.5 text-left hover:bg-bg-hover aria-pressed:bg-bg-selected"
                  onClick={() => open(row.path, false)}
                >
                  <code className="w-6 shrink-0 text-accent">{`${row.index}${row.worktree}`}</code>
                  <span className="truncate" title={row.path}>
                    {row.path}
                  </span>
                </button>
              </li>
            ))}
          </ul>
          <div className="flex flex-wrap gap-1">
            <Button
              disabled={busy || files.length === 0}
              onClick={() =>
                act(() =>
                  transport.gitStage(
                    collectionId,
                    files.map((row) => row.path),
                  ),
                )
              }
            >
              {t("git-stage-all")}
            </Button>
            <Button
              disabled={busy || indexed.length === 0}
              onClick={() => act(() => transport.gitUnstage(collectionId, indexed))}
            >
              {t("git-unstage-all")}
            </Button>
          </div>
        </section>

        <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-2 overflow-auto pl-3">
          {patch ? (
            <>
              <div className="flex flex-wrap items-center gap-1">
                <Button
                  variant="ghost"
                  aria-pressed={!staged}
                  onClick={() => file && open(file, false)}
                >
                  {t("git-view-working")}
                </Button>
                <Button
                  variant="ghost"
                  aria-pressed={staged}
                  onClick={() => file && open(file, true)}
                >
                  {t("git-view-staged")}
                </Button>
                {staged && (
                  <Button
                    disabled={busy}
                    onClick={() =>
                      changeIndex(() => transport.gitUnstage(collectionId, [file ?? ""]))
                    }
                  >
                    {t("git-unstage-all")}
                  </Button>
                )}
                <Button variant="ghost" onClick={() => setFile(undefined)}>
                  {t("git-close-diff")}
                </Button>
              </div>
              {patch.binary ? (
                <p className="text-fg-muted">{t("git-patch-binary")}</p>
              ) : patch.hunks.length === 0 ? (
                <p className="text-fg-muted">{t("git-patch-empty")}</p>
              ) : (
                <>
                  {!staged && (
                    <div className="flex flex-wrap items-center gap-2">
                      <p className="text-fg-muted">{t("git-select-hint")}</p>
                      <Button
                        variant="primary"
                        disabled={busy || selected.size === 0}
                        onClick={() =>
                          changeIndex(() =>
                            transport.gitStageLines(collectionId, file ?? "", [...selected]),
                          )
                        }
                      >
                        {t("git-stage-selection", { count: selected.size })}
                      </Button>
                    </div>
                  )}
                  {patch.hunks.map((hunk) => {
                    const ids = selectable(hunk);
                    return (
                      <div key={hunk.id} className="flex flex-col">
                        <div className="flex items-center justify-between gap-2 rounded-sm bg-bg-hover px-2 py-1">
                          <code className="min-w-0 truncate font-output" title={hunk.header}>
                            {hunk.header}
                          </code>
                          {!staged && (
                            <Button
                              disabled={busy || ids.length === 0}
                              onClick={() =>
                                changeIndex(() =>
                                  transport.gitStageLines(collectionId, file ?? "", ids),
                                )
                              }
                            >
                              {t("git-stage-hunk")}
                            </Button>
                          )}
                        </div>
                        {hunk.lines.map((line) => {
                          const sign =
                            line.kind === "add"
                              ? "+"
                              : line.kind === "del"
                                ? "-"
                                : line.kind === "meta"
                                  ? ""
                                  : " ";
                          const color =
                            line.kind === "add"
                              ? "text-success"
                              : line.kind === "del"
                                ? "text-danger"
                                : line.kind === "meta"
                                  ? "text-fg-muted"
                                  : "";
                          const number = String(line.newLine ?? line.oldLine ?? "");
                          return (
                            <label
                              key={line.id}
                              className={cn("flex items-start gap-1 font-output", color)}
                            >
                              {line.kind === "add" || line.kind === "del" ? (
                                <input
                                  type="checkbox"
                                  className="mt-1"
                                  aria-label={`${t("git-line-checkbox", { number })} ${line.kind === "add" ? "+" : "-"}`}
                                  checked={selected.has(line.id)}
                                  onChange={() => toggle(line.id)}
                                />
                              ) : (
                                <span className="inline-block w-3 shrink-0" />
                              )}
                              <span className="w-8 shrink-0 text-right text-fg-muted">
                                {line.oldLine ?? ""}
                              </span>
                              <span className="w-8 shrink-0 text-right text-fg-muted">
                                {line.newLine ?? ""}
                              </span>
                              <span className="w-3 shrink-0">{sign}</span>
                              <span className="min-w-0 whitespace-pre">{line.text}</span>
                            </label>
                          );
                        })}
                      </div>
                    );
                  })}
                </>
              )}
            </>
          ) : (
            <p className="text-fg-muted">
              {file ? t("git-diff-file", { path: file }) : t("git-select-hint")}
            </p>
          )}
        </div>
      </Split>

      <section className="flex flex-col gap-2 border-t border-border pt-3">
        <Textarea
          aria-label={t("git-commit-message")}
          placeholder={t("git-commit-message")}
          rows={2}
          value={message}
          onChange={(event) => setMessage(event.target.value)}
        />
        <details>
          <summary className="cursor-pointer text-fg-muted">{t("git-conventional-helper")}</summary>
          <div className="mt-1 flex flex-wrap items-end gap-2">
            <label className="flex flex-col gap-1">
              <span className="text-fg-muted">{t("git-conventional-type")}</span>
              <Select
                aria-label={t("git-conventional-type")}
                value={ccType}
                onChange={(event) => setCcType(event.target.value)}
              >
                {TYPES.map((type) => (
                  <option key={type} value={type}>
                    {type}
                  </option>
                ))}
              </Select>
            </label>
            <label className="flex flex-col gap-1">
              <span className="text-fg-muted">{t("git-conventional-scope")}</span>
              <Input
                aria-label={t("git-conventional-scope")}
                value={ccScope}
                onChange={(event) => setCcScope(event.target.value)}
              />
            </label>
            <label className="flex min-w-60 flex-1 flex-col gap-1">
              <span className="text-fg-muted">{t("git-conventional-description")}</span>
              <Input
                aria-label={t("git-conventional-description")}
                value={ccDescription}
                onChange={(event) => setCcDescription(event.target.value)}
              />
            </label>
            <label className="flex items-center gap-1">
              <input
                type="checkbox"
                checked={ccBreaking}
                onChange={(event) => setCcBreaking(event.target.checked)}
              />
              {t("git-conventional-breaking")}
            </label>
            <Button disabled={!ccDescription.trim()} onClick={applyConventional}>
              {t("git-conventional-apply")}
            </Button>
          </div>
        </details>
        <div className="flex flex-wrap items-center gap-3">
          <label className="flex items-center gap-1">
            <input
              type="checkbox"
              checked={amend}
              onChange={(event) => setAmend(event.target.checked)}
            />
            {t("git-amend")}
          </label>
          <label className="flex items-center gap-1">
            <input
              type="checkbox"
              checked={signOff}
              onChange={(event) => setSignOff(event.target.checked)}
            />
            {t("git-commit-signoff")}
          </label>
          <Button
            variant="primary"
            disabled={
              busy || (!message.trim() && !amend) || (!overview.lastCommit && !files.length)
            }
            onClick={commit}
          >
            {t("git-commit")}
          </Button>
        </div>
      </section>
      <GitSecrets
        collectionId={collectionId}
        snapshot={snapshot}
        busy={busy}
        act={act}
        run={run}
        setError={setError}
      />
    </div>
  );
}
