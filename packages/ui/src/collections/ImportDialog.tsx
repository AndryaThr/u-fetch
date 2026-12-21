import { createSignal, createUniqueId, For, Show } from "solid-js";
import type { CoreError, ImportApplied, ImportNote, ImportSummary } from "../bindings";
import { useApp } from "../context";
import { Dialog } from "../shell/Dialog";

/** Nœuds affichés dans l'aperçu (le reste est compté). */
const MAX_NODES = 200;

/** Clé Fluent de chaque code de remarque du rapport d'import. */
const NOTE_KEYS: Record<string, string> = {
  "auth-unsupported": "convert-auth-unsupported",
  "auth-apikey-cookie": "convert-auth-apikey-cookie",
  "scripts-kept": "convert-scripts-kept",
  "body-unsupported": "convert-body-unsupported",
  "secret-suggested": "convert-secret-suggested",
  "cookie-params": "convert-cookie-params",
  deprecated: "convert-deprecated",
  "openapi-webhooks": "convert-openapi-webhooks",
  "insomnia-tag": "convert-insomnia-tag",
  "insomnia-resource": "convert-insomnia-resource",
  "insomnia-cookies": "convert-insomnia-cookies",
};

const FORMAT_KEYS: Record<string, string> = {
  postman: "convert-format-postman",
  "postman-environment": "convert-format-postman-environment",
  insomnia: "convert-format-insomnia",
  openapi: "convert-format-openapi",
  har: "convert-format-har",
  curl: "convert-format-curl",
  "graphql-schema": "convert-format-graphql-schema",
};

type Target = "new" | "into";

/**
 * Import (plan 22) : fichier, URL ou texte collé → aperçu (arbre, environnements,
 * rapport) → écriture dans une nouvelle collection ou dans `collectionId`.
 */
export function ImportDialog(props: {
  collectionId?: string;
  onDone(applied: ImportApplied): void;
  onClose(): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const id = createUniqueId();
  const [url, setUrl] = createSignal("");
  const [text, setText] = createSignal("");
  const [summary, setSummary] = createSignal<ImportSummary>();
  const [target, setTarget] = createSignal<Target>(props.collectionId ? "into" : "new");
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<CoreError>();

  const run = async (load: () => Promise<ImportSummary | null>) => {
    setBusy(true);
    setError(undefined);
    try {
      const loaded = await load();
      if (loaded) setSummary(loaded);
    } catch (err) {
      setError(err as CoreError);
    } finally {
      setBusy(false);
    }
  };

  const apply = async () => {
    setBusy(true);
    setError(undefined);
    try {
      const into = target() === "into" ? (props.collectionId ?? null) : null;
      props.onDone(await transport.importApply(into, null));
    } catch (err) {
      setError(err as CoreError);
      setBusy(false);
    }
  };

  const note = (n: ImportNote) => {
    const key = NOTE_KEYS[n.code];
    const message = key ? t(key, n.args) : t("convert-unknown-note", { code: n.code });
    return n.location ? `${n.location} — ${message}` : message;
  };
  const format = (code: string) => {
    const key = FORMAT_KEYS[code];
    return key ? t(key) : code;
  };

  return (
    <Dialog title={t("import-title")} onClose={props.onClose} busy={busy()}>
      <div class="uf-form uf-import">
        <Show when={!summary()}>
          <p>
            <button type="button" class="uf-primary" onClick={() => run(transport.importPickFile)}>
              {t("import-source-file")}
            </button>
          </p>
          <form
            class="uf-field"
            onSubmit={(e) => {
              e.preventDefault();
              if (url().trim()) void run(() => transport.importUrl(url().trim()));
            }}
          >
            <label for={`${id}-url`}>{t("import-source-url")}</label>
            <div class="uf-field-row">
              <input
                id={`${id}-url`}
                type="url"
                value={url()}
                onInput={(e) => setUrl(e.currentTarget.value)}
              />
              <button type="submit" disabled={!url().trim()}>
                {t("import-download")}
              </button>
            </div>
          </form>
          <form
            class="uf-field"
            onSubmit={(e) => {
              e.preventDefault();
              if (text().trim()) void run(() => transport.importText("paste", text()));
            }}
          >
            <label for={`${id}-text`}>{t("import-source-paste")}</label>
            <textarea
              id={`${id}-text`}
              rows={6}
              spellcheck={false}
              value={text()}
              onInput={(e) => setText(e.currentTarget.value)}
            />
            <div>
              <button type="submit" disabled={!text().trim()}>
                {t("import-preview")}
              </button>
            </div>
          </form>
        </Show>
        <Show when={summary()}>
          {(s) => (
            <>
              <p>
                <strong>{s().name}</strong> — {t("import-format", { format: format(s().format) })}
              </p>
              <p class="uf-muted" role="status">
                {t("import-summary", {
                  requests: s().requests,
                  environments: s().environments.length,
                  files: s().files.length,
                })}
              </p>
              <Show when={s().nodes.length > 0}>
                <ul class="uf-import-tree" aria-label={t("import-tree")}>
                  <For each={s().nodes.slice(0, MAX_NODES)}>
                    {(node) => (
                      <li style={{ "padding-inline-start": `${node.depth * 1.25}em` }}>
                        <Show when={node.method}>
                          {(method) => <span class="uf-method">{method()}</span>}
                        </Show>
                        {node.name}
                      </li>
                    )}
                  </For>
                </ul>
                <Show when={s().nodes.length > MAX_NODES}>
                  <p class="uf-muted">
                    {t("import-more", { count: s().nodes.length - MAX_NODES })}
                  </p>
                </Show>
              </Show>
              <Show when={s().environments.length > 0}>
                <p>{t("import-environments", { names: s().environments.join(", ") })}</p>
              </Show>
              <Show when={s().files.length > 0}>
                <p>{t("import-files", { names: s().files.join(", ") })}</p>
              </Show>
              <Show when={s().secrets > 0}>
                <p class="uf-muted">{t("import-secrets", { count: s().secrets })}</p>
              </Show>
              <Show when={s().approximations.length > 0}>
                <details>
                  <summary>
                    {t("import-approximations", { count: s().approximations.length })}
                  </summary>
                  <ul>
                    <For each={s().approximations}>{(n) => <li>{note(n)}</li>}</For>
                  </ul>
                </details>
              </Show>
              <Show when={s().ignored.length > 0}>
                <details open>
                  <summary class="uf-warning">
                    {t("import-ignored", { count: s().ignored.length })}
                  </summary>
                  <ul>
                    <For each={s().ignored}>{(n) => <li>{note(n)}</li>}</For>
                  </ul>
                </details>
              </Show>
              <Show when={props.collectionId}>
                <fieldset>
                  <legend>{t("import-target")}</legend>
                  <label>
                    <input
                      type="radio"
                      name={`${id}-target`}
                      checked={target() === "into"}
                      onChange={() => setTarget("into")}
                    />
                    {t("import-target-into")}
                  </label>
                  <label>
                    <input
                      type="radio"
                      name={`${id}-target`}
                      checked={target() === "new"}
                      onChange={() => setTarget("new")}
                    />
                    {t("import-target-new")}
                  </label>
                </fieldset>
              </Show>
            </>
          )}
        </Show>
        <Show when={error()}>
          {(e) => (
            <p class="uf-error" role="alert">
              {i18n.error(e())}
            </p>
          )}
        </Show>
        <div class="uf-dialog-actions">
          <button type="button" onClick={props.onClose}>
            {t("import-cancel")}
          </button>
          <Show when={summary()}>
            <button type="button" onClick={() => setSummary(undefined)}>
              {t("import-back")}
            </button>
            <button type="button" class="uf-primary" disabled={busy()} onClick={apply}>
              {t("import-apply")}
            </button>
          </Show>
        </div>
      </div>
    </Dialog>
  );
}
