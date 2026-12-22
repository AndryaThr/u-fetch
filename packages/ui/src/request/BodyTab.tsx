import { useApp } from "../context";
import { Button } from "../ui/button";
import { Input, Select } from "../ui/field";
import { Icon } from "../icons";
import { CodeEditor } from "./CodeEditor";
import { KeyValueTable } from "./KeyValueTable";
import {
  BODY_TYPES,
  bodyLanguage,
  isGraphql,
  isSoap,
  type AnyRequestDraft,
  type BodyDraft,
  type BodyType,
  type FormFieldDraft,
  type GraphqlDraft,
  type RequestDraft,
  type SoapDraft,
} from "./model";

type Edit = (change: (draft: AnyRequestDraft) => AnyRequestDraft) => void;
const bar = "flex flex-wrap items-center gap-2 border-b border-border p-2";

/** Corps de la requête, selon son protocole. */
export function BodyTab({ draft, edit }: { draft: AnyRequestDraft; edit: Edit }) {
  if (isSoap(draft)) return <SoapBody draft={draft} edit={edit} />;
  if (isGraphql(draft)) return <GraphqlBody draft={draft} edit={edit} />;
  return <HttpBody draft={draft} edit={edit} />;
}

function HttpBody({ draft, edit }: { draft: RequestDraft; edit: Edit }) {
  const { t } = useApp().i18n;
  const body: BodyDraft = draft.body ?? { type: "none" };
  const patch = (next: Partial<BodyDraft>) => {
    edit((d) => ({ ...d, body: { ...body, ...next } }));
  };
  return (
    <>
      <div className={bar}>
        <Select
          aria-label={t("request-body-type")}
          value={body.type}
          onChange={(e) => patch({ type: e.target.value as BodyType })}
        >
          {BODY_TYPES.map((type) => (
            <option key={type} value={type}>
              {t(`request-body-${type}`)}
            </option>
          ))}
        </Select>
        {body.type === "none" && (
          <span className="text-fg-muted">{t("request-body-none-hint")}</span>
        )}
      </div>
      {body.type === "urlencoded" && (
        <div className="p-3">
          <KeyValueTable
            label={t("request-body-urlencoded")}
            rows={body.fields ?? []}
            onChange={(fields) => patch({ fields })}
          />
        </div>
      )}
      {body.type === "form" && (
        <FormFields fields={body.fields ?? []} onChange={(fields) => patch({ fields })} />
      )}
      {body.type === "binary" && (
        <label className="flex flex-col gap-1 p-3">
          {t("request-body-src")}
          <Input
            placeholder={t("request-body-src-placeholder")}
            value={body.src ?? ""}
            onChange={(e) => patch({ src: e.target.value })}
          />
          <span className="text-fg-muted">{t("request-body-binary-hint")}</span>
        </label>
      )}
      {["json", "xml", "text", "html", "javascript"].includes(body.type) && (
        <div className="min-h-0 flex-1">
          <CodeEditor
            label={t("request-body-content")}
            language={bodyLanguage(body.type)}
            value={body.content ?? ""}
            onChange={(content) => patch({ content })}
          />
        </div>
      )}
    </>
  );
}

function FormFields({
  fields,
  onChange,
}: {
  fields: readonly FormFieldDraft[];
  onChange(fields: FormFieldDraft[]): void;
}) {
  const { t } = useApp().i18n;
  const update = (index: number, patch: Partial<FormFieldDraft>) =>
    onChange(fields.map((field, i) => (i === index ? { ...field, ...patch } : field)));
  return (
    <div className="flex flex-col gap-2 p-3">
      {fields.length === 0 && <p className="text-fg-muted">{t("request-body-form-empty")}</p>}
      {fields.map((field, index) => {
        const file = field.type === "file";
        return (
          <div key={index} className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={field.enabled !== false}
              aria-label={t("request-kv-enabled", { name: field.name || t("request-kv-unnamed") })}
              onChange={(e) => update(index, { enabled: e.target.checked })}
            />
            <Input
              className="flex-1"
              aria-label={t("request-kv-name")}
              placeholder={t("request-kv-name")}
              value={field.name}
              onChange={(e) => update(index, { name: e.target.value })}
            />
            <Select
              aria-label={t("request-body-field-type")}
              value={field.type ?? "text"}
              onChange={(e) => update(index, { type: e.target.value as "text" | "file" })}
            >
              <option value="text">{t("request-body-field-text")}</option>
              <option value="file">{t("request-body-field-file")}</option>
            </Select>
            <Input
              className="flex-2"
              aria-label={t(file ? "request-body-src" : "request-kv-value")}
              placeholder={t(file ? "request-body-src-placeholder" : "request-kv-value")}
              value={(file ? field.src : field.value) ?? ""}
              onChange={(e) =>
                update(index, file ? { src: e.target.value } : { value: e.target.value })
              }
            />
            <Input
              className="flex-1"
              aria-label={t("request-body-content-type")}
              placeholder={t("request-body-content-type")}
              value={field.contentType ?? ""}
              onChange={(e) => update(index, { contentType: e.target.value || undefined })}
            />
            <Button
              variant="ghost"
              size="icon"
              aria-label={t("request-kv-remove")}
              title={t("request-kv-remove")}
              onClick={() => onChange(fields.filter((_, i) => i !== index))}
            >
              <Icon name="action.delete" />
            </Button>
          </div>
        );
      })}
      <Button
        variant="ghost"
        className="self-start"
        onClick={() => onChange([...fields, { name: "", value: "", type: "text", enabled: true }])}
      >
        <Icon name="action.new" />
        {t("request-body-add-field")}
      </Button>
    </div>
  );
}

function SoapBody({ draft, edit }: { draft: SoapDraft; edit: Edit }) {
  const { t } = useApp().i18n;
  return (
    <>
      <div className={bar}>
        <Select
          aria-label={t("request-soap-version")}
          value={draft.soapVersion}
          onChange={(e) =>
            edit((d) => ({ ...d, soapVersion: e.target.value as SoapDraft["soapVersion"] }))
          }
        >
          <option value="1.1">{"SOAP 1.1"}</option>
          <option value="1.2">{"SOAP 1.2"}</option>
        </Select>
        <Input
          className="flex-1"
          aria-label={t("request-soap-action")}
          placeholder={t("request-soap-action")}
          value={draft.action ?? ""}
          onChange={(e) => edit((d) => ({ ...d, action: e.target.value }))}
        />
      </div>
      <div className="min-h-0 flex-1">
        <CodeEditor
          label={t("request-soap-envelope")}
          language="xml"
          value={draft.envelope}
          onChange={(envelope) => edit((d) => ({ ...d, envelope }))}
        />
      </div>
    </>
  );
}

function GraphqlBody({ draft, edit }: { draft: GraphqlDraft; edit: Edit }) {
  const { t } = useApp().i18n;
  const patch = (next: Partial<GraphqlDraft["graphql"]>) =>
    edit((d) => (isGraphql(d) ? { ...d, graphql: { ...d.graphql, ...next } } : d));
  return (
    <>
      <div className="min-h-0 flex-2">
        <CodeEditor
          label={t("graphql-tab-query")}
          value={draft.graphql.query}
          onChange={(query) => patch({ query })}
        />
      </div>
      <h2 className="border-y border-border px-3 py-1.5 text-fg-muted">{t("graphql-variables")}</h2>
      <div className="min-h-0 flex-1">
        <CodeEditor
          label={t("graphql-variables")}
          language="json"
          value={draft.graphql.variables ?? ""}
          onChange={(variables) => patch({ variables })}
        />
      </div>
    </>
  );
}
