import { useCallback, useEffect, useState } from "react";
import type { CoreError, Diagnostic } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";

/** Diagnostics de la collection : variables non définies, secrets en clair… (plan 14). */
export function DiagnosticsDialog({
  collectionId,
  onClose,
}: {
  collectionId: string;
  onClose(): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [diagnostics, setDiagnostics] = useState<readonly Diagnostic[]>();
  const [error, setError] = useState<CoreError>();
  const load = useCallback(
    () => transport.collectionLint(collectionId).then(setDiagnostics, setError),
    [transport, collectionId],
  );
  useEffect(() => void load(), [load]);

  return (
    <Dialog title={t("diagnostics-title")} className="w-[min(760px,92vw)]" onClose={onClose}>
      {error && (
        <p role="alert" className="text-danger">
          {i18n.error(error)}
        </p>
      )}
      {!error && !diagnostics?.length && (
        <p role="status" className="text-fg-muted">
          {t(diagnostics ? "diagnostics-empty" : "diagnostics-loading")}
        </p>
      )}
      {!!diagnostics?.length && (
        <ul tabIndex={0} className="min-h-0 overflow-auto">
          {diagnostics.map((diagnostic, index) => (
            <li key={index} className="border-b border-border py-2">
              <p>{t(`lint-${diagnostic.code}`, diagnostic.args)}</p>
              <p className="truncate text-fg-muted">
                {[diagnostic.path, diagnostic.args.field].filter(Boolean).join(" · ")}
              </p>
            </li>
          ))}
        </ul>
      )}
      <DialogActions>
        <Button
          onClick={() => {
            setDiagnostics(undefined);
            setError(undefined);
            void load();
          }}
        >
          {t("diagnostics-refresh")}
        </Button>
        <Button variant="primary" onClick={onClose}>
          {t("diagnostics-close")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
