import { lintGutter } from "@codemirror/lint";
import type { EditorView } from "@codemirror/view";
import {
  completion,
  graphqlLanguageSupport,
  jump,
  stateExtensions,
  updateSchema,
} from "cm6-graphql";
import type { GraphQLSchema } from "graphql";
import { useEffect, useRef } from "react";
import { useEditorMarks, type EditorMark, type EditorPlace } from "../editor/marks";
import { CodeEditor } from "../request/CodeEditor";

/** Aides de l'éditeur : coloration, complétion guidée par le schéma, aller à la définition. */
export const graphqlExtensions = [
  graphqlLanguageSupport(),
  stateExtensions(),
  completion,
  jump,
  lintGutter(),
];

/** Éditeur de requête GraphQL, avec les diagnostics du cœur. */
export function GraphqlEditor({
  value,
  label,
  schema,
  marks,
  focus,
  onChange,
}: {
  value: string;
  label: string;
  schema?: GraphQLSchema;
  marks: readonly EditorMark[];
  focus?: EditorPlace;
  onChange(value: string): void;
}) {
  const view = useRef<EditorView>(null);

  useEffect(() => {
    if (view.current) updateSchema(view.current, schema);
  }, [schema, label]);
  useEditorMarks(view, label, marks, focus);

  return (
    <CodeEditor
      ref={view}
      value={value}
      label={label}
      extensions={graphqlExtensions}
      onChange={onChange}
    />
  );
}
