import { useState } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input } from "../ui/field";

/** Champ de secret, masqué tant qu'on ne demande pas à le voir. */
export function SecretInput({
  value,
  placeholder,
  label,
  onChange,
}: {
  value: string;
  placeholder?: string;
  /** Libellé accessible, par défaut « Nouvelle valeur secrète ». */
  label?: string;
  onChange(value: string): void;
}) {
  const { t } = useApp().i18n;
  const [shown, setShown] = useState(false);
  return (
    <span className="flex min-w-0 items-center gap-1">
      <Input
        type={shown ? "text" : "password"}
        className="w-full"
        aria-label={label ?? t("variables-secret-new-value")}
        placeholder={placeholder}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
      <Button variant="ghost" aria-pressed={shown} onClick={() => setShown(!shown)}>
        {t(shown ? "variables-secret-hide" : "variables-secret-show")}
      </Button>
    </span>
  );
}

/** Secret manquant à l'envoi : le saisir le range dans le trousseau du système. */
export function SecretPromptDialog({
  collectionId,
  envId,
  name,
  onClose,
  onSaved,
}: {
  collectionId: string;
  envId: string;
  name: string;
  onClose(): void;
  onSaved(): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [value, setValue] = useState("");
  const [error, setError] = useState<CoreError>();
  const [busy, setBusy] = useState(false);
  return (
    <Dialog title={t("variables-secret-prompt-title")} onClose={onClose}>
      <form
        className="flex flex-col gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (!value || busy) return;
          setBusy(true);
          setError(undefined);
          transport.secretSet(collectionId, envId, name, value).then(onSaved, (reason) => {
            setBusy(false);
            setError(reason as CoreError);
          });
        }}
      >
        <p>{t("variables-secret-prompt-body", { name })}</p>
        <SecretInput value={value} onChange={setValue} />
        {error && (
          <p role="alert" className="text-danger">
            {i18n.error(error)}
          </p>
        )}
        <DialogActions>
          <Button onClick={onClose}>{t("collection-cancel")}</Button>
          <Button type="submit" variant="primary" disabled={!value || busy}>
            {t("variables-secret-prompt-save")}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
