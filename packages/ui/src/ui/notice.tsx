import type { ReactNode } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { Button } from "./button";
import { Dialog, DialogActions } from "./dialog";

/** Erreur du cœur, traduite ; rien si tout va bien. */
export function ErrorText({ error }: { error?: CoreError }) {
  const { i18n } = useApp();
  return error ? (
    <p role="alert" className="text-danger">
      {i18n.error(error)}
    </p>
  ) : null;
}

/** Confirmation d'une action qui détruit quelque chose. */
export function ConfirmDialog({
  title,
  confirm,
  onConfirm,
  onClose,
  children,
}: {
  title: string;
  confirm: string;
  onConfirm(): void;
  onClose(): void;
  children: ReactNode;
}) {
  const { t } = useApp().i18n;
  return (
    <Dialog title={title} onClose={onClose}>
      <p>{children}</p>
      <DialogActions>
        <Button onClick={onClose}>{t("collection-cancel")}</Button>
        <Button
          variant="danger"
          onClick={() => {
            onClose();
            onConfirm();
          }}
        >
          {confirm}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
