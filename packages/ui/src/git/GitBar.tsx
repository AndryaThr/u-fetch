import { useCallback, useEffect, useState } from "react";
import type { CollectionInfo, CoreError, FileStatus, GitOverview } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";

const FETCH_EVERY = 5 * 60_000;

interface Status {
  overview: GitOverview;
  files: readonly FileStatus[];
  /** Nom du dépôt distant, sinon du dossier. */
  repository: string;
  remote: boolean;
}

/** `https://hôte/équipe/boutique.git`, `git@hôte:équipe/boutique.git` ou un dossier → `boutique`. */
export const repositoryName = (place: string) =>
  place
    .replace(/[/\\]+$/, "")
    .replace(/\.git$/, "")
    .split(/[/\\:]/)
    .pop() ?? place;

const changed = (letter: string) => letter.trim() !== "" && letter !== ".";

/** Fichiers indexés, modifiés sans être indexés, et en conflit. */
export function countFiles(files: readonly FileStatus[]) {
  const clean = files.filter((file) => !file.conflict);
  return {
    conflicts: files.length - clean.length,
    staged: clean.filter((file) => changed(file.index) && file.index !== "?").length,
    unstaged: clean.filter((file) => changed(file.worktree) || file.index === "?").length,
  };
}

/**
 * Barre git de la collection ouverte (plan 78) : dépôt, branche, fichiers à commiter,
 * commits à tirer et à pousser. Absente hors d'un dépôt. `git.autoFetch` y récupère les
 * changements distants.
 */
export function GitBar({
  collection,
  dialogOpen,
  onOpen,
}: {
  collection: CollectionInfo;
  /** Dialogue git ouvert : la barre se relit quand il se ferme. */
  dialogOpen: boolean;
  onOpen(): void;
}) {
  const { i18n, transport, settings, trees, language } = useApp();
  const { t } = i18n;
  const { id, path } = collection;
  const [status, setStatus] = useState<Status>();
  const [fetched, setFetched] = useState<Date>();
  const [error, setError] = useState<CoreError>();
  const [busy, setBusy] = useState(false);
  const [locked, setLocked] = useState(false);
  useSignal(settings.effective);
  const autoFetch = settings.get<boolean>("git.autoFetch") ?? false;
  const entries = useSignal(trees.get(id).entries);

  const read = useCallback(async (): Promise<Status | undefined> => {
    try {
      const [overview, files, remotes] = await Promise.all([
        transport.gitOverview(id),
        transport.gitStatus(id),
        transport.gitRemotes(id),
      ]);
      const remote = remotes.find(({ name }) => name === "origin") ?? remotes[0];
      return {
        overview,
        files,
        repository: repositoryName(remote?.url ?? path),
        remote: remote !== undefined,
      };
    } catch {
      // Pas un dépôt : rien à montrer.
      return undefined;
    }
  }, [transport, id, path]);

  // Un fichier de la collection a changé, ou la fenêtre redevient active.
  useEffect(() => {
    if (!dialogOpen) void read().then(setStatus);
  }, [read, entries, dialogOpen]);
  useEffect(() => {
    const again = () => void read().then(setStatus);
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, [read]);

  const remote = status?.remote ?? false;
  useEffect(() => {
    if (!autoFetch || !remote) return;
    // Hors ligne, ce travail de fond ne dérange personne et réessaie plus tard. Il ne
    // pose aucune question : la barre dit qu'une connexion est requise.
    const quiet = () =>
      void transport
        .gitFetch(id, null, false, true)
        .then(() => {
          setFetched(new Date());
          setLocked(false);
          return read();
        })
        .then(setStatus)
        .catch(({ code }: CoreError) => {
          if (code === "git-sign-in-needed" || code === "git-host-changed") setLocked(true);
        });
    quiet();
    const timer = setInterval(quiet, FETCH_EVERY);
    return () => clearInterval(timer);
  }, [autoFetch, remote, transport, id, read]);

  if (!status) return null;
  const { overview, files, repository } = status;
  const counts = countFiles(files);
  const act = async (action: () => Promise<unknown>) => {
    setBusy(true);
    setError(undefined);
    try {
      await action();
      setFetched(new Date());
      setLocked(false);
    } catch (reason) {
      setError(reason as CoreError);
    } finally {
      setStatus(await read());
      setBusy(false);
    }
  };
  const count = (key: "conflicts" | "staged" | "unstaged", color: string) =>
    counts[key] > 0 && <span className={color}>{t(`git-bar-${key}`, { count: counts[key] })}</span>;

  return (
    <footer
      aria-label={t("git-bar", { name: collection.name })}
      className="uf-zone flex h-8 shrink-0 items-center gap-1 overflow-hidden border-t border-border bg-bg px-2 whitespace-nowrap"
    >
      <button
        type="button"
        title={t("git-bar-open")}
        className="flex h-full min-w-0 cursor-pointer items-center gap-3 px-1 hover:bg-bg-hover"
        onClick={onOpen}
      >
        <span className="truncate font-semibold">{repository}</span>
        <span className="flex min-w-0 items-center gap-1.5">
          <Icon name="git.branch" className="size-3.5" />
          <span className="truncate">{overview.branch ?? t("git-bar-detached")}</span>
        </span>
        <span className="flex items-center gap-2">
          {overview.operation && (
            <span className="text-warning">{t("git-operation", { name: overview.operation })}</span>
          )}
          {count("conflicts", "text-danger")}
          {count("staged", "text-success")}
          {count("unstaged", "text-warning")}
          {files.length === 0 && <span className="text-fg-muted">{t("git-bar-clean")}</span>}
        </span>
      </button>
      <span className="flex-1" />
      <p
        role="status"
        className={cn("min-w-0 truncate", error ? "text-danger" : "text-fg-muted")}
        title={error && i18n.error(error)}
      >
        {error
          ? i18n.error(error)
          : [
              fetched &&
                t("git-bar-fetched", {
                  time: fetched.toLocaleTimeString(language, { timeStyle: "short" }),
                }),
              !overview.upstream
                ? t("git-bar-local")
                : overview.ahead + overview.behind === 0 &&
                  t("git-bar-synced", { upstream: overview.upstream }),
            ]
              .filter(Boolean)
              .join(" · ")}
      </p>
      {locked && (
        <Button
          variant="ghost"
          className="h-6 px-2 text-warning"
          disabled={busy}
          onClick={() => void act(() => transport.gitFetch(id, null, false, false))}
        >
          {t("git-bar-sign-in")}
        </Button>
      )}
      {overview.behind > 0 && (
        <Button
          variant="ghost"
          className="h-6 px-2"
          disabled={busy}
          onClick={() => void act(() => transport.gitPull(id, null))}
        >
          <Icon name="action.down" className="size-3.5" />
          {t("git-bar-pull", { count: overview.behind })}
        </Button>
      )}
      {remote && (overview.ahead > 0 || !overview.upstream) && (
        <Button
          variant="ghost"
          className="h-6 px-2"
          disabled={busy}
          onClick={() => void act(() => transport.gitPush(id, null, !overview.upstream))}
        >
          <Icon name="action.up" className="size-3.5" />
          {overview.upstream ? t("git-bar-push", { count: overview.ahead }) : t("git-push")}
        </Button>
      )}
      {remote && (
        <Button
          variant="ghost"
          size="icon"
          className="size-6"
          disabled={busy}
          aria-label={t("git-fetch")}
          title={t("git-fetch")}
          onClick={() => void act(() => transport.gitFetch(id, null, false, false))}
        >
          <Icon name="git.fetch" className={cn("size-3.5", busy && "animate-spin")} />
        </Button>
      )}
    </footer>
  );
}
