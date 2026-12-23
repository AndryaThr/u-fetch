import { useState } from "react";
import type { TagRow } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Input, Select } from "../ui/field";
import { ConfirmDialog } from "../ui/notice";
import type { GitPanelProps } from "./GitShared";

/** Tags : léger ou annoté, suppression locale/distante, poussée (plan 37). */
export function GitTags({ collectionId, snapshot, busy, act }: GitPanelProps) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [name, setName] = useState("");
  const [message, setMessage] = useState("");
  const [target, setTarget] = useState("");
  const [remote, setRemote] = useState("");
  const [deleting, setDeleting] = useState<TagRow>();
  const [remoteDeleting, setRemoteDeleting] = useState<TagRow>();

  const remoteName =
    snapshot.remotes.find((row) => row.name === remote)?.name ??
    snapshot.remotes[0]?.name ??
    "origin";

  const create = () => {
    if (!name.trim()) return;
    act(async () => {
      await transport.gitTagCreate(
        collectionId,
        name.trim(),
        message.trim() || null,
        target.trim() || null,
      );
      setName("");
      setMessage("");
      setTarget("");
    });
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto">
      <section aria-label={t("git-tag-create")} className="flex flex-wrap items-end gap-2">
        <label className="flex flex-col gap-1">
          <span className="text-fg-muted">{t("git-tag-name")}</span>
          <Input
            aria-label={t("git-tag-name")}
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
        </label>
        <label className="flex flex-col gap-1">
          <span className="text-fg-muted">{t("git-tag-message")}</span>
          <Input
            aria-label={t("git-tag-message")}
            value={message}
            onChange={(event) => setMessage(event.target.value)}
          />
        </label>
        <label className="flex flex-col gap-1">
          <span className="text-fg-muted">{t("git-tag-target")}</span>
          <Input
            aria-label={t("git-tag-target")}
            value={target}
            onChange={(event) => setTarget(event.target.value)}
          />
        </label>
        <Button variant="primary" disabled={busy || !name.trim()} onClick={create}>
          {t("git-tag-create")}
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

      {snapshot.tags.length === 0 && <p className="text-fg-muted">{t("git-tag-empty")}</p>}

      <ul className="flex flex-col gap-2">
        {snapshot.tags.map((tag) => (
          <li key={tag.name} className="flex flex-col gap-1 border-t border-border pt-2">
            <p className="flex flex-wrap items-baseline gap-2">
              <strong>{tag.name}</strong>
              <code className="text-fg-muted">{tag.commit.slice(0, 7)}</code>
              <span className="text-fg-muted">
                {t(tag.annotated ? "git-tag-annotated" : "git-tag-light")}
              </span>
              {tag.message && <span className="truncate">{tag.message}</span>}
            </p>
            <div className="flex flex-wrap gap-1">
              {snapshot.remotes.length > 0 && (
                <>
                  <Button
                    variant="ghost"
                    disabled={busy}
                    onClick={() =>
                      act(() => transport.gitTagPush(collectionId, remoteName, tag.name))
                    }
                  >
                    {t("git-tag-push")}
                  </Button>
                  <Button variant="danger" disabled={busy} onClick={() => setRemoteDeleting(tag)}>
                    {t("git-tag-delete-remote")}
                  </Button>
                </>
              )}
              <Button variant="ghost" disabled={busy} onClick={() => setDeleting(tag)}>
                {t("git-tag-delete")}
              </Button>
            </div>
          </li>
        ))}
      </ul>

      {deleting && (
        <ConfirmDialog
          title={t("git-tag-delete-confirm", { name: deleting.name })}
          confirm={t("git-tag-delete")}
          onClose={() => setDeleting(undefined)}
          onConfirm={() => act(() => transport.gitTagDelete(collectionId, deleting.name))}
        >
          {t("git-tag-delete-confirm", { name: deleting.name })}
        </ConfirmDialog>
      )}

      {remoteDeleting && (
        <ConfirmDialog
          title={t("git-tag-delete-remote-confirm", {
            name: remoteDeleting.name,
            remote: remoteName,
          })}
          confirm={t("git-tag-delete-remote")}
          onClose={() => setRemoteDeleting(undefined)}
          onConfirm={() =>
            act(() => transport.gitTagDeleteRemote(collectionId, remoteName, remoteDeleting.name))
          }
        >
          {t("git-tag-delete-remote-warning")}
        </ConfirmDialog>
      )}
    </div>
  );
}
