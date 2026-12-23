import { useState } from "react";
import type { StashRow } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Input } from "../ui/field";
import { ConfirmDialog } from "../ui/notice";
import { Patch } from "./Changes";
import type { GitPanelProps } from "./GitShared";

/** Stash : non suivis en option, aperçu et application d'une entrée précise (plan 37). */
export function GitStash({ collectionId, snapshot, busy, act, run }: GitPanelProps) {
  const { i18n, transport, language } = useApp();
  const { t } = i18n;
  const [message, setMessage] = useState("");
  const [untracked, setUntracked] = useState(false);
  const [shown, setShown] = useState<{ selector: string; text: string }>();
  const [dropping, setDropping] = useState<StashRow>();

  const push = () =>
    act(async () => {
      await transport.gitStashPush(collectionId, message.trim() || null, untracked);
      setMessage("");
      setUntracked(false);
    });

  const preview = (index: number) =>
    void run(async () => {
      const text = await transport.gitStashShow(collectionId, index);
      setShown({ selector: `stash@{${index}}`, text });
    });

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto">
      <section aria-label={t("git-tab-stash")} className="flex flex-wrap items-end gap-2">
        <label className="flex min-w-64 flex-1 flex-col gap-1">
          <span className="text-fg-muted">{t("git-stash-message")}</span>
          <Input
            aria-label={t("git-stash-message")}
            value={message}
            onChange={(event) => setMessage(event.target.value)}
          />
        </label>
        <label className="flex items-center gap-1">
          <input
            type="checkbox"
            checked={untracked}
            onChange={(event) => setUntracked(event.target.checked)}
          />
          {t("git-stash-untracked")}
        </label>
        <Button variant="primary" disabled={busy} onClick={push}>
          {t("git-stash-new")}
        </Button>
      </section>

      {snapshot.stashes.length === 0 && <p className="text-fg-muted">{t("git-stash-empty")}</p>}

      <ul className="flex flex-col gap-2">
        {snapshot.stashes.map((row) => (
          <li key={row.selector} className="flex flex-col gap-1 border-t border-border pt-2">
            <p className="flex flex-wrap items-baseline gap-2">
              <code>{row.selector}</code>
              <span className="truncate">{row.message}</span>
              <span className="text-fg-muted">
                {new Date((row.date ?? 0) * 1000).toLocaleString(language)}
              </span>
            </p>
            <div className="flex flex-wrap gap-1">
              <Button variant="ghost" disabled={busy} onClick={() => preview(row.index)}>
                {t("git-stash-preview")}
              </Button>
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => act(() => transport.gitStashApply(collectionId, row.index))}
              >
                {t("git-stash-apply")}
              </Button>
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => act(() => transport.gitStashPop(collectionId, row.index))}
              >
                {t("git-stash-restore")}
              </Button>
              <Button variant="danger" disabled={busy} onClick={() => setDropping(row)}>
                {t("git-stash-delete")}
              </Button>
            </div>
          </li>
        ))}
      </ul>

      {shown && (
        <section aria-label={t("git-stash-show-title", { selector: shown.selector })}>
          <h3 className="font-semibold">
            {t("git-stash-show-title", { selector: shown.selector })}
          </h3>
          <Patch text={shown.text} />
        </section>
      )}

      {dropping && (
        <ConfirmDialog
          title={t("git-stash-delete-confirm", { selector: dropping.selector })}
          confirm={t("git-stash-delete")}
          onClose={() => setDropping(undefined)}
          onConfirm={() => act(() => transport.gitStashDrop(collectionId, dropping.index))}
        >
          {t("git-stash-delete-warning")}
        </ConfirmDialog>
      )}
    </div>
  );
}
