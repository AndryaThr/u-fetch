import { useEffect, useState } from "react";
import type { CoreError, FieldVersion } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { ErrorText } from "../ui/notice";

/** Historique d'un champ d'un élément : qui l'a modifié, quand et avec quelle valeur. */
export function FieldBlameDialog({
  collectionId,
  itemId,
  path,
  onClose,
}: {
  collectionId: string;
  itemId: string;
  path: string;
  onClose(): void;
}) {
  const { i18n, transport, language } = useApp();
  const { t } = i18n;
  const [versions, setVersions] = useState<readonly FieldVersion[]>();
  const [error, setError] = useState<CoreError>();
  const [index, setIndex] = useState(0);

  useEffect(() => {
    let live = true;
    transport.fieldBlame(collectionId, itemId, path).then(
      (list) => live && setVersions(list),
      (reason: CoreError) => live && setError(reason),
    );
    return () => {
      live = false;
    };
  }, [transport, collectionId, itemId, path]);

  const total = versions?.length ?? 0;
  const current = versions?.[index];

  return (
    <Dialog
      title={t("git-blame-title", { path })}
      className="w-[min(720px,92vw)]"
      onClose={onClose}
    >
      <ErrorText error={error} />
      {!versions && (
        <p role="status" className="text-fg-muted">
          {t("git-blame-loading")}
        </p>
      )}
      {versions?.length === 0 && <p className="text-fg-muted">{t("git-blame-empty")}</p>}
      {current && (
        <>
          <p>{t("git-blame-by", { author: current.author, commit: current.commit.slice(0, 7) })}</p>
          <p className="text-fg-muted">
            {new Date((current.date ?? 0) * 1000).toLocaleString(language)} · {current.message}
          </p>
          <pre
            tabIndex={0}
            className="max-h-64 overflow-auto rounded-sm border border-border bg-bg-raised p-2 font-output break-all whitespace-pre-wrap"
          >
            {current.value}
          </pre>
          <div className="flex flex-wrap items-center gap-2">
            <Button disabled={total - 1 <= index} onClick={() => setIndex(index + 1)}>
              {t("git-blame-previous")}
            </Button>
            <Button disabled={index <= 0} onClick={() => setIndex(index - 1)}>
              {t("git-blame-next")}
            </Button>
            <span className="text-fg-muted">
              {t("git-blame-position", { index: index + 1, total })}
            </span>
          </div>
        </>
      )}
      <DialogActions>
        <Button onClick={onClose}>{t("git-blame-close")}</Button>
      </DialogActions>
    </Dialog>
  );
}
