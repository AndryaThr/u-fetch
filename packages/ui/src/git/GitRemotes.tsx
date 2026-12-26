import { useState } from "react";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input } from "../ui/field";
import { ConfirmDialog } from "../ui/notice";
import type { GitPanelProps } from "./GitShared";

/** Remotes : ajouter, modifier, supprimer, fetch/prune, pull, force-with-lease (plan 37). */
export function GitRemotes({ collectionId, snapshot, busy, act }: GitPanelProps) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [editing, setEditing] = useState<{ name: string; url: string }>();
  const [removing, setRemoving] = useState<string>();
  const [lease, setLease] = useState(false);
  const [prune, setPrune] = useState(true);

  const add = () => {
    if (!name.trim() || !url.trim()) return;
    act(async () => {
      await transport.gitRemoteAdd(collectionId, name.trim(), url.trim());
      setName("");
      setUrl("");
    });
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto">
      <section aria-label={t("git-remote-add")} className="flex flex-wrap items-end gap-2">
        <label className="flex flex-col gap-1">
          <span className="text-fg-muted">{t("git-remote-name")}</span>
          <Input
            aria-label={t("git-remote-name")}
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
        </label>
        <label className="flex min-w-72 flex-1 flex-col gap-1">
          <span className="text-fg-muted">{t("git-remote-url")}</span>
          <Input
            aria-label={t("git-remote-url")}
            value={url}
            onChange={(event) => setUrl(event.target.value)}
          />
        </label>
        <Button variant="primary" disabled={busy || !name.trim() || !url.trim()} onClick={add}>
          {t("git-remote-add")}
        </Button>
      </section>

      <section className="flex flex-wrap items-center gap-2">
        <label className="flex items-center gap-1">
          <input
            type="checkbox"
            checked={prune}
            onChange={(event) => setPrune(event.target.checked)}
          />
          {t("git-prune")}
        </label>
        <Button
          disabled={busy}
          onClick={() => act(() => transport.gitFetch(collectionId, null, prune, false))}
        >
          {t("git-fetch-all")}
        </Button>
        <Button disabled={busy} onClick={() => act(() => transport.gitPull(collectionId, null))}>
          {t("git-pull")}
        </Button>
        <Button variant="danger" disabled={busy} onClick={() => setLease(true)}>
          {t("git-remote-push-force-lease")}
        </Button>
      </section>

      {snapshot.remotes.length === 0 && <p className="text-fg-muted">{t("git-remote-empty")}</p>}

      <ul className="flex flex-col gap-2">
        {snapshot.remotes.map((row) => (
          <li key={row.name} className="flex flex-col gap-1 border-t border-border pt-2">
            <p className="flex flex-wrap items-baseline gap-2">
              <strong>{row.name}</strong>
              <code className="break-all">{row.url}</code>
            </p>
            {row.pushUrl && (
              <p className="text-fg-muted">
                <code className="break-all">{row.pushUrl}</code>
              </p>
            )}
            <div className="flex flex-wrap gap-1">
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => act(() => transport.gitFetch(collectionId, row.name, false, false))}
              >
                {t("git-remote-fetch")}
              </Button>
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => act(() => transport.gitFetch(collectionId, row.name, true, false))}
              >
                {t("git-remote-fetch-prune")}
              </Button>
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => setEditing({ name: row.name, url: row.url })}
              >
                {t("git-remote-edit")}
              </Button>
              <Button variant="danger" disabled={busy} onClick={() => setRemoving(row.name)}>
                {t("git-remote-remove")}
              </Button>
            </div>
          </li>
        ))}
      </ul>

      {editing && (
        <Dialog title={t("git-remote-edit")} onClose={() => setEditing(undefined)}>
          <label className="flex flex-col gap-1">
            <span className="text-fg-muted">{t("git-remote-url")}</span>
            <Input
              aria-label={t("git-remote-url")}
              value={editing.url}
              onChange={(event) => setEditing({ ...editing, url: event.target.value })}
            />
          </label>
          <DialogActions>
            <Button onClick={() => setEditing(undefined)}>{t("collection-cancel")}</Button>
            <Button
              variant="primary"
              disabled={busy || !editing.url.trim()}
              onClick={() => {
                const pending = editing;
                setEditing(undefined);
                act(() => transport.gitRemoteSet(collectionId, pending.name, pending.url.trim()));
              }}
            >
              {t("git-remote-save")}
            </Button>
          </DialogActions>
        </Dialog>
      )}

      {removing && (
        <ConfirmDialog
          title={t("git-remote-remove-confirm", { name: removing })}
          confirm={t("git-remote-remove")}
          onClose={() => setRemoving(undefined)}
          onConfirm={() => act(() => transport.gitRemoteRemove(collectionId, removing))}
        >
          {t("git-remote-remove-warning")}
        </ConfirmDialog>
      )}

      {lease && (
        <ConfirmDialog
          title={t("git-force-lease-confirm")}
          confirm={t("git-remote-push-force-lease")}
          onClose={() => setLease(false)}
          onConfirm={() => act(() => transport.gitPushForceWithLease(collectionId, null))}
        >
          {t("git-force-lease-warning", { count: snapshot.overview.behind })}
        </ConfirmDialog>
      )}
    </div>
  );
}
