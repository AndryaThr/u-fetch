import { createSignal, For, onMount, Show } from "solid-js";
import type { CoreError, Diagnostic } from "../bindings";
import { useApp } from "../context";
import { Dialog } from "../shell/Dialog";

/** Panneau des diagnostics de collection (plan 14). */
export function DiagnosticsDialog(props: { collectionId: string; onClose(): void }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [diagnostics, setDiagnostics] = createSignal<Diagnostic[]>();
  const [error, setError] = createSignal<CoreError>();

  const reload = () => {
    setDiagnostics(undefined);
    setError(undefined);
    transport
      .collectionLint(props.collectionId)
      .then(setDiagnostics)
      .catch((reason: CoreError) => setError(reason));
  };
  onMount(reload);

  return (
    <Dialog title={t("diagnostics-title")} onClose={props.onClose} class="uf-dialog-wide">
      <Show when={error()}>
        {(reason) => (
          <p class="uf-error" role="alert">
            {i18n.error(reason())}
          </p>
        )}
      </Show>
      <Show when={diagnostics()} fallback={<p class="uf-muted">{t("diagnostics-loading")}</p>}>
        <Show
          when={diagnostics()!.length > 0}
          fallback={<p class="uf-muted">{t("diagnostics-empty")}</p>}
        >
          <ul class="uf-diagnostics">
            <For each={diagnostics()}>
              {(diagnostic) => (
                <li>
                  <span class="uf-diagnostic-message">
                    {t(`lint-${diagnostic.code}`, diagnostic.args)}
                  </span>
                  <span class="uf-muted uf-path">
                    {diagnostic.path}
                    <Show when={diagnostic.args.field}>{(field) => <> · {field()}</>}</Show>
                  </span>
                </li>
              )}
            </For>
          </ul>
        </Show>
      </Show>
      <div class="uf-dialog-actions">
        <button type="button" onClick={reload}>
          {t("diagnostics-refresh")}
        </button>
        <button type="button" class="uf-primary" onClick={props.onClose}>
          {t("diagnostics-close")}
        </button>
      </div>
    </Dialog>
  );
}
