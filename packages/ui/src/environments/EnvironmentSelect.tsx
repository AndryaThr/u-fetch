import { useEffect } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Select } from "../ui/field";

/** Environnement actif de la collection. */
export function EnvironmentSelect({
  collectionId,
  onError,
}: {
  collectionId: string;
  onError(error: CoreError | undefined): void;
}) {
  const { i18n, transport, environments: all } = useApp();
  const { t } = i18n;
  const store = all.get(collectionId);
  const environments = useSignal(store.state);
  const environment = environments?.environments.find((env) => env.active);
  useEffect(() => void store.load().catch(() => {}), [store]);
  return (
    <>
      {environment?.protected && (
        <Icon name="env.protected" label={t("variables-protected")} className="text-warning" />
      )}
      <Select
        className="max-w-52"
        aria-label={t("variables-environment")}
        value={environments?.active ?? ""}
        onChange={(e) => {
          onError(undefined);
          transport
            .environmentActivate(collectionId, e.target.value || null)
            .then(store.set)
            .catch((reason: CoreError) => onError(reason));
        }}
      >
        <option value="">{t("variables-no-environment")}</option>
        {environments?.environments.map((env) => (
          <option key={env.id} value={env.id}>
            {env.name}
          </option>
        ))}
      </Select>
    </>
  );
}

/** Confirmation d'un envoi vers un environnement protégé. */
export function ProtectedConfirm({
  environment,
  onConfirm,
  onClose,
}: {
  environment: string;
  onConfirm(): void;
  onClose(): void;
}) {
  const { t } = useApp().i18n;
  return (
    <Dialog title={t("variables-protected-confirm-title")} onClose={onClose}>
      <p>{t("variables-protected-confirm-body", { name: environment })}</p>
      <DialogActions>
        <Button onClick={onClose}>{t("request-cancel")}</Button>
        <Button variant="primary" onClick={onConfirm}>
          {t("request-send")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
