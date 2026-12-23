import { useApp } from "../context";
import type { FieldSpec, RealtimeDraft } from "../realtime/model";
import { OptionsForm } from "../realtime/OptionsForm";
import type { GraphqlDraft, GraphqlFileDraft } from "../request/model";
import { Button } from "../ui/button";
import { Input } from "../ui/field";

const FIELDS: readonly FieldSpec[] = [
  { path: "graphql.validateResponse", kind: "boolean", label: "graphql-option-validateResponse" },
  { path: "graphql.persistedQuery", kind: "boolean", label: "graphql-option-persistedQuery" },
  { path: "graphql.connectionInit", kind: "json", label: "graphql-option-connectionInit" },
  { path: "graphql.batch", kind: "json", label: "graphql-option-batch" },
];

/** Réglages d'envoi d'une requête GraphQL, et fichiers du transport `multipart`. */
export function GraphqlOptions({
  draft,
  onChange,
}: {
  draft: GraphqlDraft;
  onChange(patch: Partial<GraphqlDraft>): void;
}) {
  const { t } = useApp().i18n;
  const files = draft.graphql.files ?? [];
  const setFiles = (next: GraphqlFileDraft[]) =>
    onChange({ graphql: { ...draft.graphql, files: next.length ? next : undefined } });
  const setFile = (index: number, patch: Partial<GraphqlFileDraft>) =>
    setFiles(files.map((file, at) => (at === index ? { ...file, ...patch } : file)));
  return (
    <>
      <OptionsForm
        fields={FIELDS}
        draft={draft as unknown as RealtimeDraft}
        edit={(change) =>
          onChange(change(draft as unknown as RealtimeDraft) as unknown as GraphqlDraft)
        }
      />
      <section aria-label={t("graphql-files")} className="flex flex-col gap-2 p-3 pt-0">
        <h2 className="font-semibold">{t("graphql-files")}</h2>
        <p className="text-fg-muted">{t("graphql-files-hint")}</p>
        {files.map((file, index) => (
          <div key={index} className="flex flex-wrap gap-2">
            <Input
              className="flex-1"
              aria-label={t("graphql-files-variable")}
              placeholder={t("graphql-files-variable")}
              value={file.variable}
              onChange={(e) => setFile(index, { variable: e.target.value })}
            />
            <Input
              className="flex-2"
              aria-label={t("graphql-files-src")}
              placeholder={t("graphql-files-src")}
              value={file.src}
              onChange={(e) => setFile(index, { src: e.target.value })}
            />
            <Input
              className="flex-1"
              aria-label={t("graphql-files-type")}
              placeholder={t("graphql-files-type")}
              value={file.contentType ?? ""}
              onChange={(e) => setFile(index, { contentType: e.target.value || undefined })}
            />
            <Button onClick={() => setFiles(files.filter((_, at) => at !== index))}>
              {t("graphql-files-remove")}
            </Button>
          </div>
        ))}
        <Button
          className="self-start"
          onClick={() => setFiles([...files, { variable: "file", src: "" }])}
        >
          {t("graphql-files-add")}
        </Button>
      </section>
    </>
  );
}
