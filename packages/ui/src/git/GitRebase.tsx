import { useEffect, useState } from "react";
import type { CoreError, RebasePreview, TodoAction, TodoItem } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input, Textarea } from "../ui/field";
import { Menu, MenuItem } from "../ui/menu";
import { ConfirmDialog, ErrorText } from "../ui/notice";
import type { GitPanelProps } from "./GitShared";

const SIMPLE_ACTIONS = ["pick", "squash", "fixup", "drop"] as const;

/** Rebase interactif : réordonne, fusionne, renomme ou supprime des commits (plan 60). */
export function GitRebase({ collectionId, snapshot, busy, act, run }: GitPanelProps) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [base, setBase] = useState("");
  const [loaded, setLoaded] = useState<string>();
  const [todo, setTodo] = useState<TodoItem[]>();
  const [subjects, setSubjects] = useState<Record<string, string>>({});
  const [preview, setPreview] = useState<RebasePreview>();
  const [previewError, setPreviewError] = useState<CoreError>();
  const [reword, setReword] = useState<{ commit: string; message: string }>();
  const [confirming, setConfirming] = useState(false);
  const [drag, setDrag] = useState<number>();

  const load = () => {
    const value = base.trim();
    if (!value) return;
    void run(async () => {
      const [plan, log] = await Promise.all([
        transport.gitRebasePlan(collectionId, value),
        transport.gitLog(collectionId, 1000),
      ]);
      setLoaded(value);
      setTodo(plan);
      setSubjects(Object.fromEntries(log.map((commit) => [commit.id, commit.message])));
      setPreview(undefined);
      setPreviewError(undefined);
    });
  };

  useEffect(() => {
    if (!todo || !loaded) return;
    let stale = false;
    const timer = setTimeout(() => {
      transport.gitRebasePreview(collectionId, loaded, todo).then(
        (value) => {
          if (stale) return;
          setPreview(value);
          setPreviewError(undefined);
        },
        (reason: CoreError) => {
          if (stale) return;
          setPreview(undefined);
          setPreviewError(reason);
        },
      );
    }, 120);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [transport, collectionId, loaded, todo]);

  const short = (id: string) => id.slice(0, 7);
  const change = (index: number, action: TodoAction) =>
    setTodo((rows) => rows?.map((row, i) => (i === index ? { ...row, action } : row)));
  const move = (from: number, to: number) =>
    setTodo((rows) => {
      if (!rows || from === to || to < 0 || to >= rows.length) return rows;
      const next = [...rows];
      const [item] = next.splice(from, 1);
      if (item) next.splice(to, 0, item);
      return next;
    });
  const execute = () => {
    if (!todo || !loaded) return;
    act(() => transport.gitRebaseInteractive(collectionId, loaded, todo));
    setTodo(undefined);
    setPreview(undefined);
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2">
      <div className="flex flex-wrap items-end gap-2">
        <datalist id="git-rebase-refs">
          {snapshot.branches.map((branch) => (
            <option key={branch.name} value={branch.name} />
          ))}
          {snapshot.remoteBranches.map((name) => (
            <option key={name} value={name} />
          ))}
          {snapshot.graph.commits.map((commit) => (
            <option key={commit.id} value={commit.short} label={commit.message} />
          ))}
        </datalist>
        <label className="flex flex-col gap-1">
          <span className="text-fg-muted">{t("git-rebase-base")}</span>
          <Input
            aria-label={t("git-rebase-base")}
            list="git-rebase-refs"
            placeholder={t("git-rebase-base-hint")}
            value={base}
            onChange={(event) => setBase(event.target.value)}
          />
        </label>
        <Button disabled={busy || !base.trim()} onClick={load}>
          {t("git-rebase-load")}
        </Button>
      </div>

      {!todo && <p className="text-fg-muted">{t("git-rebase-hint")}</p>}
      {todo?.length === 0 && <p className="text-fg-muted">{t("git-rebase-empty")}</p>}
      {todo && todo.length > 0 && (
        <>
          <p className="text-fg-muted">{t("git-rebase-loaded", { count: todo.length })}</p>
          <ol className="flex min-h-0 flex-1 flex-col gap-1 overflow-auto">
            {todo.map((item, index) => (
              <li
                key={item.commit}
                draggable
                onDragStart={(event) => {
                  setDrag(index);
                  event.dataTransfer.setData("text/plain", String(index));
                  event.dataTransfer.effectAllowed = "move";
                }}
                onDragOver={(event) => event.preventDefault()}
                onDrop={(event) => {
                  event.preventDefault();
                  if (drag !== undefined) move(drag, index);
                  setDrag(undefined);
                }}
                onDragEnd={() => setDrag(undefined)}
                className="flex items-center gap-2 rounded-sm border border-border px-2 py-1 aria-grabbed:bg-bg-selected"
                aria-grabbed={drag === index}
                title={t("git-rebase-drag")}
              >
                <Icon name="app.history" label={t("git-rebase-drag")} className="text-fg-muted" />
                <code>{short(item.commit)}</code>
                <span className="min-w-0 flex-1 truncate">
                  {subjects[item.commit] ?? short(item.commit)}
                </span>
                <span className="rounded-full border border-border px-2 text-accent">
                  {t(`git-rebase-action-${item.action.action}`)}
                </span>
                <Button
                  variant="ghost"
                  size="icon"
                  disabled={busy || index === 0}
                  aria-label={t("git-rebase-up")}
                  title={t("git-rebase-up")}
                  onClick={() => move(index, index - 1)}
                >
                  <Icon name="action.up" />
                </Button>
                <Button
                  variant="ghost"
                  size="icon"
                  disabled={busy || index === todo.length - 1}
                  aria-label={t("git-rebase-down")}
                  title={t("git-rebase-down")}
                  onClick={() => move(index, index + 1)}
                >
                  <Icon name="action.down" />
                </Button>
                <Menu
                  trigger={
                    <Button
                      variant="ghost"
                      size="icon"
                      aria-label={t("git-rebase-actions", { id: short(item.commit) })}
                    >
                      <Icon name="action.more" />
                    </Button>
                  }
                >
                  {SIMPLE_ACTIONS.map((action) => (
                    <MenuItem key={action} onSelect={() => change(index, { action })}>
                      {t(`git-rebase-action-${action}`)}
                    </MenuItem>
                  ))}
                  <MenuItem
                    onSelect={() =>
                      setReword({
                        commit: item.commit,
                        message:
                          item.action.action === "reword"
                            ? item.action.message
                            : (subjects[item.commit] ?? ""),
                      })
                    }
                  >
                    {t("git-rebase-action-reword")}
                  </MenuItem>
                </Menu>
              </li>
            ))}
          </ol>
        </>
      )}

      {previewError && <ErrorText error={previewError} />}
      {preview && (
        <section aria-label={t("git-rebase-preview-title")} className="flex flex-col gap-1">
          <h3 className="font-semibold">{t("git-rebase-preview-title")}</h3>
          <ol className="list-decimal pl-5">
            {preview.commits.map((item) => (
              <li key={item.commit}>
                <code>{short(item.commit)}</code> <span>{item.message.split("\n")[0]}</span>
                {item.merged.length > 0 && (
                  <span className="text-fg-muted">
                    {" · "}
                    {t("git-rebase-merged", {
                      ids: item.merged.map((id) => short(id)).join(", "),
                    })}
                  </span>
                )}
              </li>
            ))}
          </ol>
          {preview.dropped.length > 0 && (
            <p className="text-fg-muted">
              {t("git-rebase-dropped", { count: preview.dropped.length })}
            </p>
          )}
        </section>
      )}

      {todo && todo.length > 0 && (
        <div className="flex gap-2">
          <Button variant="primary" disabled={busy || !preview} onClick={() => setConfirming(true)}>
            {t("git-rebase-run")}
          </Button>
        </div>
      )}

      {reword && (
        <Dialog
          title={t("git-rebase-reword-title", { id: short(reword.commit) })}
          onClose={() => setReword(undefined)}
        >
          <label className="flex flex-col gap-1">
            <span className="text-fg-muted">{t("git-rebase-reword-label")}</span>
            <Textarea
              aria-label={t("git-rebase-reword-label")}
              rows={5}
              value={reword.message}
              onChange={(event) => setReword({ ...reword, message: event.target.value })}
            />
          </label>
          <DialogActions>
            <Button onClick={() => setReword(undefined)}>{t("collection-cancel")}</Button>
            <Button
              variant="primary"
              disabled={busy || !reword.message.trim()}
              onClick={() => {
                const pending = reword;
                const index = todo?.findIndex((item) => item.commit === pending.commit) ?? -1;
                if (index < 0) {
                  setReword(undefined);
                  return;
                }
                change(index, { action: "reword", message: pending.message.trim() });
                setReword(undefined);
              }}
            >
              {t("git-rebase-reword-apply")}
            </Button>
          </DialogActions>
        </Dialog>
      )}

      {confirming && (
        <ConfirmDialog
          title={t("git-rebase-confirm-title")}
          confirm={t("git-rebase-confirm")}
          onClose={() => setConfirming(false)}
          onConfirm={execute}
        >
          {t("git-rebase-confirm-warning")}
        </ConfirmDialog>
      )}
    </div>
  );
}
