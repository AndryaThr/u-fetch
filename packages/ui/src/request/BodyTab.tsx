import { createEffect, createSignal, Index, onCleanup, Show } from "solid-js";
import type { ResolvedVarView, TemplatePreview } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { CodeEditor } from "./CodeEditor";
import { KeyValueTable } from "./KeyValueTable";
import {
  BODY_TYPES,
  type BodyDraft,
  type BodyType,
  type FormFieldDraft,
  bodyLanguage,
} from "./model";

/** Onglet Corps : texte (CodeMirror), champs urlencoded / form-data, fichier binaire. */
export function BodyTab(props: {
  body: BodyDraft;
  onChange(body: BodyDraft): void;
  /** Rend un gabarit avec ses variables (coloration et infobulle CodeMirror). */
  preview?: (template: string) => Promise<TemplatePreview>;
  variableLabel?: (reference: ResolvedVarView) => string;
  /** Change quand l'environnement actif change : force un nouvel aperçu. */
  previewKey?: unknown;
}) {
  const { t } = useApp().i18n;
  const [varRefs, setVarRefs] = createSignal<readonly ResolvedVarView[]>([]);
  let previewSeq = 0;
  let previewTimer: ReturnType<typeof setTimeout> | undefined;
  const type = () => props.body.type;
  const fields = () => props.body.fields ?? [];

  const setType = (next: BodyType) => {
    const body: BodyDraft = { ...props.body, type: next };
    if ((next === "form" || next === "urlencoded") && !body.fields) body.fields = [];
    props.onChange(body);
  };
  const setContent = (content: string) => props.onChange({ ...props.body, content });
  const setFields = (next: FormFieldDraft[]) => props.onChange({ ...props.body, fields: next });
  const patch = (index: number, changes: Partial<FormFieldDraft>) => {
    setFields(fields().map((row, i) => (i === index ? { ...row, ...changes } : row)));
  };
  const addField = () => setFields([...fields(), { name: "", value: "", enabled: true }]);
  const removeField = (index: number) => setFields(fields().filter((_, i) => i !== index));

  // Aperçu asynchrone des variables du corps (débouncé, réponses obsolètes ignorées).
  createEffect(() => {
    const body = props.body;
    const preview = props.preview;
    void props.previewKey;
    if (!preview || !bodyLanguage(body.type)) {
      setVarRefs([]);
      return;
    }
    const text = body.content ?? "";
    const seq = ++previewSeq;
    if (previewTimer !== undefined) clearTimeout(previewTimer);
    previewTimer = setTimeout(() => {
      preview(text)
        .then((result) => {
          if (seq === previewSeq) setVarRefs(result.refs);
        })
        .catch(() => {});
    }, 120);
  });
  onCleanup(() => {
    if (previewTimer !== undefined) clearTimeout(previewTimer);
    previewSeq += 1;
  });

  return (
    <div class="uf-body-tab">
      <label class="uf-body-type">
        <span>{t("request-body-type")}</span>
        <select value={type()} onChange={(e) => setType(e.currentTarget.value as BodyType)}>
          {BODY_TYPES.map((kind) => (
            <option value={kind}>{t(`request-body-${kind}`)}</option>
          ))}
        </select>
      </label>
      <Show when={type() === "none"}>
        <p class="uf-muted">{t("request-body-none-hint")}</p>
      </Show>
      <Show when={bodyLanguage(type())}>
        {(language) => (
          <div class="uf-body-editor">
            <CodeEditor
              value={props.body.content ?? ""}
              language={language()}
              label={t("request-body-content")}
              variableRefs={varRefs()}
              variableLabel={props.variableLabel}
              onChange={setContent}
            />
          </div>
        )}
      </Show>
      <Show when={type() === "urlencoded"}>
        <KeyValueTable
          rows={fields()}
          onChange={(rows) => setFields(rows as FormFieldDraft[])}
          bulk
          label={t("request-body-urlencoded")}
        />
      </Show>
      <Show when={type() === "form"}>
        <div class="uf-form-table-wrap">
          <Show when={fields().length === 0}>
            <p class="uf-muted">{t("request-body-form-empty")}</p>
          </Show>
          <table class="uf-kv uf-form-fields">
            <thead>
              <tr>
                <th scope="col">
                  <span class="uf-sr-only">{t("request-kv-enabled-column")}</span>
                </th>
                <th scope="col">{t("request-kv-name")}</th>
                <th scope="col">{t("request-body-field-type")}</th>
                <th scope="col">{t("request-kv-value")}</th>
                <th scope="col">{t("request-body-content-type")}</th>
                <th scope="col">
                  <span class="uf-sr-only">{t("request-kv-remove-column")}</span>
                </th>
              </tr>
            </thead>
            <tbody aria-label={t("request-body-form")}>
              <Index each={fields()}>
                {(row, index) => (
                  <tr>
                    <td>
                      <input
                        type="checkbox"
                        checked={row().enabled !== false}
                        aria-label={t("request-kv-enabled", {
                          name: row().name || t("request-kv-unnamed"),
                        })}
                        onChange={(e) => patch(index, { enabled: e.currentTarget.checked })}
                      />
                    </td>
                    <td>
                      <input
                        type="text"
                        value={row().name}
                        aria-label={t("request-kv-name")}
                        placeholder={t("request-kv-name")}
                        onInput={(e) => patch(index, { name: e.currentTarget.value })}
                      />
                    </td>
                    <td>
                      <select
                        value={row().type ?? "text"}
                        aria-label={t("request-body-field-type")}
                        onChange={(e) =>
                          patch(index, { type: e.currentTarget.value as "text" | "file" })
                        }
                      >
                        <option value="text">{t("request-body-field-text")}</option>
                        <option value="file">{t("request-body-field-file")}</option>
                      </select>
                    </td>
                    <td>
                      <Show
                        when={(row().type ?? "text") === "file"}
                        fallback={
                          <input
                            type="text"
                            value={row().value ?? ""}
                            aria-label={t("request-kv-value")}
                            placeholder={t("request-kv-value")}
                            onInput={(e) => patch(index, { value: e.currentTarget.value })}
                          />
                        }
                      >
                        <input
                          type="text"
                          value={row().src ?? ""}
                          aria-label={t("request-body-src")}
                          placeholder={t("request-body-src")}
                          onInput={(e) => patch(index, { src: e.currentTarget.value })}
                        />
                      </Show>
                    </td>
                    <td>
                      <input
                        type="text"
                        value={row().contentType ?? ""}
                        aria-label={t("request-body-content-type")}
                        placeholder={t("request-body-content-type")}
                        onInput={(e) => patch(index, { contentType: e.currentTarget.value })}
                      />
                    </td>
                    <td>
                      <button
                        type="button"
                        class="uf-icon-button"
                        aria-label={t("request-kv-remove")}
                        title={t("request-kv-remove")}
                        onClick={() => removeField(index)}
                      >
                        <Icon name="action.delete" />
                      </button>
                    </td>
                  </tr>
                )}
              </Index>
            </tbody>
          </table>
          <button type="button" class="uf-link uf-kv-add" onClick={addField}>
            <Icon name="action.new" /> {t("request-body-add-field")}
          </button>
        </div>
      </Show>
      <Show when={type() === "binary"}>
        <label class="uf-body-src">
          <span>{t("request-body-src")}</span>
          <input
            type="text"
            value={props.body.src ?? ""}
            placeholder={t("request-body-src-placeholder")}
            onInput={(e) => props.onChange({ ...props.body, src: e.currentTarget.value })}
          />
        </label>
        <p class="uf-muted">{t("request-body-binary-hint")}</p>
      </Show>
    </div>
  );
}
