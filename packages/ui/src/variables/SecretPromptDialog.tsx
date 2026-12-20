import { createSignal, Show } from "solid-js";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { Dialog } from "../shell/Dialog";

/** Invite « valeur manquante » : saisit un secret dans le trousseau de l'OS. */
export function SecretPromptDialog(props: {
  collectionId: string;
  envId: string;
  name: string;
  onClose(): void;
  onSaved(): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [value, setValue] = createSignal("");
  const [revealed, setRevealed] = createSignal(false);
  const [error, setError] = createSignal<CoreError>();
  const [busy, setBusy] = createSignal(false);
  const save = () => {
    if (value() === "") return;
    setError(undefined);
    setBusy(true);
    transport
      .secretSet(props.collectionId, props.envId, props.name, value())
      .then(() => {
        setBusy(false);
        props.onSaved();
      })
      .catch((reason: CoreError) => {
        setBusy(false);
        setError(reason);
      });
  };
  return (
    <Dialog title={t("variables-secret-prompt-title")} onClose={props.onClose} busy={busy()}>
      <p>{t("variables-secret-prompt-body", { name: props.name })}</p>
      <div class="uf-field-row">
        <input
          type={revealed() ? "text" : "password"}
          aria-label={t("variables-secret-new-value")}
          value={value()}
          autocomplete="off"
          spellcheck={false}
          onInput={(e) => setValue(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") save();
          }}
        />
        <button
          type="button"
          aria-label={revealed() ? t("variables-secret-hide") : t("variables-secret-show")}
          onClick={() => setRevealed((shown) => !shown)}
        >
          {revealed() ? t("variables-secret-hide") : t("variables-secret-show")}
        </button>
      </div>
      <Show when={error()}>
        {(reason) => (
          <p class="uf-error" role="alert">
            {i18n.error(reason())}
          </p>
        )}
      </Show>
      <div class="uf-dialog-actions">
        <button type="button" onClick={props.onClose}>
          {t("collection-cancel")}
        </button>
        <button type="button" class="uf-primary" disabled={busy() || value() === ""} onClick={save}>
          {t("variables-secret-prompt-save")}
        </button>
      </div>
    </Dialog>
  );
}
