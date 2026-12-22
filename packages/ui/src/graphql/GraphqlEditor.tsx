import { lintGutter, setDiagnostics, type Diagnostic } from "@codemirror/lint";
import type { EditorState } from "@codemirror/state";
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
import { CodeEditor } from "../request/CodeEditor";

/** Position à mettre en évidence dans la requête (lignes et colonnes à partir de 1). */
export interface QueryMark {
  line: number;
  column: number;
  endLine?: number;
  endColumn?: number;
  message: string;
}

/** Aides de l'éditeur : coloration, complétion guidée par le schéma, aller à la définition. */
export const graphqlExtensions = [
  graphqlLanguageSupport(),
  stateExtensions(),
  completion,
  jump,
  lintGutter(),
];

/** Décalage d'une position ligne/colonne (à partir de 1), borné au document. */
export function offsetOf(doc: EditorState["doc"], line: number, column: number): number {
  const at = doc.line(Math.min(Math.max(line, 1), doc.lines));
  return Math.min(at.from + Math.max(column - 1, 0), at.to);
}

/**
 * Éditeur de requête GraphQL. Les diagnostics viennent du cœur (`marks`) et un
 * nouveau `focus` place le curseur sur une position.
 */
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
  marks: readonly QueryMark[];
  focus?: { line: number; column: number };
  onChange(value: string): void;
}) {
  const view = useRef<EditorView>(null);

  useEffect(() => {
    if (view.current) updateSchema(view.current, schema);
  }, [schema, label]);

  useEffect(() => {
    const editor = view.current;
    if (!editor) return;
    const { doc } = editor.state;
    const diagnostics = marks.map((mark): Diagnostic => {
      const from = offsetOf(doc, mark.line, mark.column);
      const end = offsetOf(doc, mark.endLine ?? mark.line, mark.endColumn ?? mark.column + 1);
      return { from, to: Math.max(end, from), severity: "error", message: mark.message };
    });
    editor.dispatch(setDiagnostics(editor.state, diagnostics));
  }, [marks, label]);

  useEffect(() => {
    const editor = view.current;
    if (!editor || !focus) return;
    const anchor = offsetOf(editor.state.doc, focus.line, focus.column);
    editor.dispatch({ selection: { anchor }, scrollIntoView: true });
    editor.focus();
  }, [focus]);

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
