import { lazy, Suspense } from "react";
import { useApp } from "../context";
import { Select } from "../ui/field";
import { PathField } from "../ui/path-field";
import { CellCheck, CellInput, RowsTable } from "../ui/table";
import { KeyValueTable } from "./KeyValueTable";
import {
  BODY_TYPES,
  bodyLanguage,
  isLlm,
  isRequest,
  isSoap,
  type AnyRequestDraft,
  type BodyDraft,
  type BodyType,
  type FormFieldDraft,
  type RequestDraft,
} from "./model";
import { TemplateEditor } from "./TemplateEditor";

/** Éditeur et moteur GraphQL, chargés à la première requête GraphQL. */
const GraphqlPanel = lazy(() => import("../graphql/GraphqlPanel"));
/** Éditeur SOAP, chargé à la première requête SOAP. */
const SoapPanel = lazy(() => import("../soap/SoapPanel"));
/** Conversation LLM, chargée à la première requête LLM. */
const LlmPanel = lazy(() => import("../llm/LlmPanel"));

type Edit = (change: (draft: AnyRequestDraft) => AnyRequestDraft) => void;
interface BodyProps<Draft> {
  collectionId: string;
  path: string;
  draft: Draft;
  edit: Edit;
}
const bar = "flex flex-wrap items-center gap-2 border-b border-border p-2";

/** Corps de la requête, selon son protocole. */
export function BodyTab({
  draft,
  answeredId,
  ...props
}: BodyProps<AnyRequestDraft> & {
  /** Envoi dont la réponse est complète. */
  answeredId?: number;
}) {
  const { t } = useApp().i18n;
  if (isRequest(draft)) return <HttpBody {...props} draft={draft} />;
  const { collectionId, path, edit } = props;
  const panel = {
    collectionId,
    path,
    onChange: (patch: object) => edit((d) => ({ ...d, ...patch })),
  };
  return (
    <Suspense fallback={<p className="p-4 text-fg-muted">{t("request-loading")}</p>}>
      {isSoap(draft) ? (
        <SoapPanel {...panel} draft={draft} />
      ) : isLlm(draft) ? (
        <LlmPanel draft={draft} onChange={panel.onChange} />
      ) : (
        <GraphqlPanel {...panel} draft={draft} answeredId={answeredId} />
      )}
    </Suspense>
  );
}

function HttpBody({ collectionId, path, draft, edit }: BodyProps<RequestDraft>) {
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
            noun="field"
            label={t("request-body-urlencoded")}
            rows={body.fields ?? []}
            onChange={(fields) => patch({ fields })}
          />
        </div>
      )}
      {body.type === "form" && (
        <FormFields
          collectionId={collectionId}
          fields={body.fields ?? []}
          onChange={(fields) => patch({ fields })}
        />
      )}
      {body.type === "binary" && (
        <label className="flex flex-col gap-1 p-3">
          {t("request-body-src")}
          <PathField
            collectionId={collectionId}
            placeholder={t("request-body-src-placeholder")}
            value={body.src ?? ""}
            onChange={(src) => patch({ src })}
          />
          <span className="text-fg-muted">{t("request-body-binary-hint")}</span>
        </label>
      )}
      {["json", "xml", "text", "html", "javascript"].includes(body.type) && (
        <div className="min-h-0 flex-1">
          <TemplateEditor
            collectionId={collectionId}
            path={path}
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
  collectionId,
  fields,
  onChange,
}: {
  collectionId: string;
  fields: readonly FormFieldDraft[];
  onChange(fields: FormFieldDraft[]): void;
}) {
  const { t } = useApp().i18n;
  return (
    <div className="p-3">
      <RowsTable<FormFieldDraft>
        label={t("request-body-form")}
        className="min-w-120"
        columns={[
          "request-kv-enabled-column",
          "request-kv-name",
          "request-body-field-type",
          "request-kv-value",
          "request-body-content-type",
        ]}
        rows={fields}
        blank={{ name: "", value: "", type: "text", enabled: true }}
        add={t("request-kv-add-field")}
        empty={t("request-kv-empty-field")}
        isOff={(field) => field.enabled === false}
        onChange={onChange}
      >
        {(field, update) => {
          const file = field.type === "file";
          return (
            <>
              <CellCheck
                checked={field.enabled !== false}
                label={t("request-kv-enabled", { name: field.name || t("request-kv-unnamed") })}
                onChange={(e) => update({ enabled: e.target.checked })}
              />
              <td>
                <CellInput
                  aria-label={t("request-kv-name")}
                  value={field.name}
                  onChange={(e) => update({ name: e.target.value })}
                />
              </td>
              <td>
                <Select
                  className="w-full rounded-none border-transparent bg-transparent"
                  aria-label={t("request-body-field-type")}
                  value={field.type ?? "text"}
                  onChange={(e) => update({ type: e.target.value as "text" | "file" })}
                >
                  <option value="text">{t("request-body-field-text")}</option>
                  <option value="file">{t("request-body-field-file")}</option>
                </Select>
              </td>
              <td>
                {file ? (
                  <PathField
                    as={CellInput}
                    collectionId={collectionId}
                    aria-label={t("request-body-src")}
                    placeholder={t("request-body-src-placeholder")}
                    value={field.src ?? ""}
                    onChange={(src) => update({ src })}
                  />
                ) : (
                  <CellInput
                    aria-label={t("request-kv-value")}
                    value={field.value ?? ""}
                    onChange={(e) => update({ value: e.target.value })}
                  />
                )}
              </td>
              <td>
                <CellInput
                  aria-label={t("request-body-content-type")}
                  value={field.contentType ?? ""}
                  onChange={(e) => update({ contentType: e.target.value || undefined })}
                />
              </td>
            </>
          );
        }}
      </RowsTable>
    </div>
  );
}
