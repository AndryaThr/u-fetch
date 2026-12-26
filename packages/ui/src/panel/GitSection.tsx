import { useCallback, useState } from "react";
import type { CommitRow, IndexEntry } from "../bindings";
import { useApp } from "../context";
import { ChangeList } from "../git/Changes";
import { ItemHistoryDialog } from "../git/ItemHistoryDialog";
import { Button } from "../ui/button";
import { ConfirmDialog, ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";
import { Block } from "./Block";
import { useAnswer, useRevision } from "./hooks";

const SHOWN = 10;

/** Fichier de l'élément dans git : état, écart avec le dernier commit, versions. */
export function GitSection({
  collectionId,
  entry,
  busy,
}: {
  collectionId: string;
  entry: IndexEntry;
  /** Un dialogue est ouvert : la section se relit quand il se ferme. */
  busy: boolean;
}) {
  const { i18n, transport, language, drafts } = useApp();
  const { t } = i18n;
  const { id, path } = entry;
  const revision = useRevision(collectionId);
  const { error: failure, run } = useTask();
  const [restoring, setRestoring] = useState<CommitRow>();
  const [versionsOpen, setVersionsOpen] = useState(false);
  const { value, error } = useAnswer(
    useCallback(
      async () => {
        const [files, versions] = await Promise.all([
          transport.gitStatus(collectionId),
          transport.itemHistory(collectionId, path, SHOWN),
        ]);
        // Les chemins du statut partent de la racine du dépôt.
        const status = files.find((file) => file.path === path || file.path.endsWith(`/${path}`));
        const last = versions[0];
        const difference =
          status && last
            ? await transport.itemCompare(collectionId, path, last.commit.id, null)
            : undefined;
        return { status, versions, difference };
      },
      // oxlint-disable-next-line react-hooks/exhaustive-deps
      [transport, collectionId, path, revision, busy, versionsOpen],
    ),
  );

  const state = !value
    ? undefined
    : value.status?.conflict
      ? "conflict"
      : value.versions.length === 0
        ? "new"
        : value.status
          ? "modified"
          : "clean";
  return (
    <>
      <ErrorText error={[error, failure]} className="p-3" />
      {value && (
        <>
          <Block title={t("panel-git-state")}>
            <p role="status">{t(`panel-git-${state}`)}</p>
            {value.difference?.changes && <ChangeList changes={value.difference.changes} />}
            {value.difference && !value.difference.changes && (
              <p className="text-fg-muted">{t("diff-unreadable")}</p>
            )}
          </Block>
          {value.versions.length > 0 && (
            <Block
              title={t("panel-git-commits")}
              action={
                <Button variant="ghost" onClick={() => setVersionsOpen(true)}>
                  {t("panel-git-compare")}
                </Button>
              }
            >
              <ul className="flex flex-col gap-2">
                {value.versions.map(({ commit }) => (
                  <li key={commit.id} className="flex items-start gap-2">
                    <div className="min-w-0 flex-1">
                      <p className="truncate" title={commit.message}>
                        {commit.message}
                      </p>
                      <p className="truncate text-fg-muted">
                        {[
                          commit.author,
                          new Date((commit.date ?? 0) * 1000).toLocaleDateString(language),
                          commit.short,
                        ].join(" · ")}
                      </p>
                    </div>
                    <Button
                      variant="ghost"
                      aria-label={`${t("git-item-restore")} ${commit.short}`}
                      onClick={() => setRestoring(commit)}
                    >
                      {t("panel-git-restore")}
                    </Button>
                  </li>
                ))}
              </ul>
            </Block>
          )}
        </>
      )}
      {restoring && (
        <ConfirmDialog
          title={t("git-item-restore")}
          confirm={t("git-item-restore-confirm")}
          onClose={() => setRestoring(undefined)}
          onConfirm={() =>
            void run(async () => {
              await transport.itemRestore(collectionId, path, restoring.id);
              drafts.reload(collectionId, id);
            })
          }
        >
          {t("git-item-restore-warning", { id: restoring.short })}
        </ConfirmDialog>
      )}
      {versionsOpen && (
        <ItemHistoryDialog
          collectionId={collectionId}
          entry={entry}
          onClose={() => setVersionsOpen(false)}
        />
      )}
    </>
  );
}
