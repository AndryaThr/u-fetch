import { autocompletion } from "@codemirror/autocomplete";
import { lintGutter, setDiagnostics, type Diagnostic } from "@codemirror/lint";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import {
  completion,
  graphqlLanguageSupport,
  jump,
  stateExtensions,
  updateSchema,
} from "cm6-graphql";
import { basicSetup } from "codemirror";
import type { GraphQLSchema } from "graphql";
import { createEffect, onCleanup, onMount } from "solid-js";
import { ufEditorTheme } from "../theme/codemirror";

/** Position à mettre en évidence dans la requête (lignes et colonnes à partir de 1). */
export interface QueryMark {
  line: number;
  column: number;
  endLine?: number;
  endColumn?: number;
  message: string;
}

/** Décalage d'une position ligne/colonne (à partir de 1), borné au document. */
export function offsetOf(doc: EditorState["doc"], line: number, column: number): number {
  const at = doc.line(Math.min(Math.max(line, 1), doc.lines));
  return Math.min(at.from + Math.max(column - 1, 0), at.to);
}

/**
 * Éditeur de requête GraphQL : coloration, autocomplétion guidée par le schéma
 * (champs, arguments, énumérations, doc), aller à la définition ; les diagnostics
 * viennent du cœur (`marks`) et `focus` place le curseur sur une position.
 */
export function GraphqlEditor(props: {
  value: string;
  label: string;
  schema?: GraphQLSchema;
  marks: readonly QueryMark[];
  focus?: { line: number; column: number; seq: number };
  onChange(value: string): void;
}) {
  let host: HTMLDivElement | undefined;
  let view: EditorView | undefined;
  let internal = false;

  onMount(() => {
    view = new EditorView({
      parent: host!,
      state: EditorState.create({
        doc: props.value,
        extensions: [
          basicSetup,
          ufEditorTheme,
          graphqlLanguageSupport(),
          stateExtensions(props.schema),
          autocompletion({ override: [] }),
          completion,
          jump,
          lintGutter(),
          EditorView.contentAttributes.of({ "aria-label": props.label, spellcheck: "false" }),
          EditorView.updateListener.of((update) => {
            if (update.docChanged && !internal) props.onChange(update.state.doc.toString());
          }),
        ],
      }),
    });
  });
  createEffect(() => {
    const value = props.value;
    if (!view || view.state.doc.toString() === value) return;
    internal = true;
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: value } });
    internal = false;
  });
  createEffect(() => {
    const schema = props.schema;
    if (view) updateSchema(view, schema);
  });
  createEffect(() => {
    const marks = props.marks;
    if (!view) return;
    const doc = view.state.doc;
    const diagnostics: Diagnostic[] = marks.map((mark) => {
      const from = offsetOf(doc, mark.line, mark.column);
      const end = offsetOf(doc, mark.endLine ?? mark.line, mark.endColumn ?? mark.column + 1);
      return { from, to: Math.max(end, from), severity: "error", message: mark.message };
    });
    view.dispatch(setDiagnostics(view.state, diagnostics));
  });
  createEffect(() => {
    const focus = props.focus;
    if (!view || !focus) return;
    const at = offsetOf(view.state.doc, focus.line, focus.column);
    view.dispatch({ selection: { anchor: at }, scrollIntoView: true });
    view.focus();
  });
  onCleanup(() => view?.destroy());

  return <div class="uf-code-editor" data-zone="editor" ref={(el) => (host = el)} />;
}
