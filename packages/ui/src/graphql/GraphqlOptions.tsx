import type { FieldSpec, RealtimeDraft } from "../realtime/model";
import { OptionsForm } from "../realtime/OptionsForm";
import { FileRows } from "../request/FileRows";
import type { GraphqlDraft } from "../request/model";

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
  return (
    <>
      <OptionsForm
        fields={FIELDS}
        draft={draft as unknown as RealtimeDraft}
        edit={(change) =>
          onChange(change(draft as unknown as RealtimeDraft) as unknown as GraphqlDraft)
        }
      />
      <FileRows
        prefix="graphql-files"
        name="variable"
        fallback="file"
        rows={draft.graphql.files ?? []}
        onChange={(files) => onChange({ graphql: { ...draft.graphql, files } })}
      />
    </>
  );
}
