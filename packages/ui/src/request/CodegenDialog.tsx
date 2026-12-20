import { createSignal, For, onMount, Show } from "solid-js";
import type { CoreError, JsonValue } from "../bindings";
import { useApp } from "../context";
import { Dialog } from "../shell/Dialog";

const GENERATORS = ["curl", "fetch", "python-requests"] as const;

/** « Copier comme… » : aperçu du code généré pour la requête résolue (plan 23, lot 1). */
export function CodegenDialog(props: {
  collectionId: string;
  path: string;
  request: JsonValue;
  onClose(): void;
}) {
  const { i18n, transport } = useApp();
  const { t, error } = i18n;
  const [generator, setGenerator] = createSignal<string>("curl");
  const [source, setSource] = createSignal("");
  const [failure, setFailure] = createSignal<CoreError>();
  const [busy, setBusy] = createSignal(false);
  const [copied, setCopied] = createSignal(false);

  const load = (id: string) => {
    setGenerator(id);
    setBusy(true);
    setFailure(undefined);
    setCopied(false);
    transport
      .codegen(props.collectionId, props.path, props.request, id)
      .then(setSource)
      .catch((reason: CoreError) => setFailure(reason))
      .finally(() => setBusy(false));
  };
  onMount(() => load("curl"));
  const copy = () => {
    navigator.clipboard
      ?.writeText(source())
      .then(() => setCopied(true))
      .catch(() => setCopied(false));
  };

  return (
    <Dialog title={t("codegen-title")} onClose={props.onClose} busy={busy()} class="uf-dialog-wide">
      <label class="uf-request-field">
        <span>{t("codegen-generator")}</span>
        <select value={generator()} onChange={(event) => load(event.currentTarget.value)}>
          <For each={GENERATORS}>{(id) => <option value={id}>{t(`codegen-${id}`)}</option>}</For>
        </select>
      </label>
      <Show when={failure()}>
        {(reason) => (
          <p class="uf-error" role="alert">
            {error(reason())}
          </p>
        )}
      </Show>
      <Show when={!busy() && failure() === undefined}>
        <pre class="uf-response-body" data-zone="output" tabIndex={0}>
          <code>{source()}</code>
        </pre>
      </Show>
      <Show when={busy()}>
        <p class="uf-muted" role="status">
          {t("codegen-loading")}
        </p>
      </Show>
      <div class="uf-dialog-actions">
        <button type="button" onClick={props.onClose}>
          {t("collection-cancel")}
        </button>
        <button type="button" class="uf-primary" onClick={copy} disabled={busy()}>
          {copied() ? t("codegen-copied") : t("codegen-copy")}
        </button>
      </div>
    </Dialog>
  );
}
