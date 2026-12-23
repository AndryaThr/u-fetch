import { useEffect, useState } from "react";
import type { ReflogEntry, RestorePreview } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { ConfirmDialog } from "../ui/notice";
import type { GitPanelProps } from "./GitShared";
import { PreviewSummary } from "./GitShared";

/** Annuler la dernière opération par le reflog (git reset --keep), avec aperçu (plan 37). */
export function GitUndo({ collectionId, snapshot, busy, act, run }: GitPanelProps) {
  const { i18n, transport, language } = useApp();
  const { t } = i18n;
  const [loaded, setLoaded] = useState<{
    signature: string;
    preview?: RestorePreview;
    nothing: boolean;
  }>();
  const [confirmUndo, setConfirmUndo] = useState(false);
  const [reflogAsk, setReflogAsk] = useState<{ entry: ReflogEntry; preview: RestorePreview }>();

  const signature = `${snapshot.reflog.length}:${snapshot.reflog[0]?.id ?? ""}:${snapshot.overview.lastCommit?.id ?? ""}`;

  useEffect(() => {
    let stale = false;
    transport.gitUndoPreview(collectionId).then(
      (value) => !stale && setLoaded({ signature, preview: value, nothing: false }),
      () => !stale && setLoaded({ signature, nothing: true }),
    );
    return () => {
      stale = true;
    };
  }, [transport, collectionId, signature]);

  const preview = loaded?.signature === signature ? loaded.preview : undefined;
  const nothing = loaded?.signature === signature && loaded.nothing;

  const askReflog = (entry: ReflogEntry) =>
    void run(async () =>
      setReflogAsk({
        entry,
        preview: await transport.gitReflogPreview(collectionId, entry.id),
      }),
    );

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto">
      <section aria-label={t("git-undo-title")} className="flex flex-col gap-2">
        <h3 className="font-semibold">{t("git-undo-title")}</h3>
        {nothing && <p className="text-fg-muted">{t("git-undo-empty")}</p>}
        {preview && (
          <>
            <p>{t("git-undo-operation", { operation: preview.operation })}</p>
            <p>{t("git-undo-target", { id: preview.short, message: preview.message })}</p>
            <PreviewSummary preview={preview} />
            <Button
              variant="danger"
              className="self-start"
              disabled={busy}
              onClick={() => setConfirmUndo(true)}
            >
              {t("git-undo-button")}
            </Button>
          </>
        )}
      </section>

      <section
        aria-label={t("git-reflog")}
        className="flex flex-col gap-2 border-t border-border pt-2"
      >
        <h3 className="font-semibold">{t("git-reflog")}</h3>
        <ul className="flex flex-col gap-1">
          {snapshot.reflog.map((entry) => (
            <li key={entry.selector} className="flex flex-wrap items-center gap-2">
              <code className="text-fg-muted">{entry.selector}</code>
              <code>{entry.short}</code>
              <span className="min-w-0 truncate">{entry.message}</span>
              <span className="text-fg-muted">
                {new Date((entry.date ?? 0) * 1000).toLocaleString(language)}
              </span>
              <Button
                variant="ghost"
                disabled={busy}
                aria-label={t("git-reflog-restore-entry", { selector: entry.selector })}
                onClick={() => askReflog(entry)}
              >
                {t("git-reflog-restore")}
              </Button>
            </li>
          ))}
        </ul>
      </section>

      {confirmUndo && preview && (
        <ConfirmDialog
          title={t("git-undo-confirm", { operation: preview.operation })}
          confirm={t("git-undo-button")}
          onClose={() => setConfirmUndo(false)}
          onConfirm={() => act(() => transport.gitUndo(collectionId))}
        >
          {t("git-undo-warning")}
        </ConfirmDialog>
      )}

      {reflogAsk && (
        <ConfirmDialog
          title={t("git-reflog-confirm", { id: reflogAsk.entry.short })}
          confirm={t("git-reflog-restore")}
          onClose={() => setReflogAsk(undefined)}
          onConfirm={() => act(() => transport.gitReflogRestore(collectionId, reflogAsk.entry.id))}
        >
          <span className="block">{t("git-reflog-warning")}</span>
          <PreviewSummary preview={reflogAsk.preview} />
        </ConfirmDialog>
      )}
    </div>
  );
}
