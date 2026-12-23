import { setDiagnostics, type Diagnostic } from "@codemirror/lint";
import type { EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { useEffect, type RefObject } from "react";

/** Position à mettre en évidence dans un éditeur (lignes et colonnes à partir de 1). */
export interface EditorMark {
  line: number;
  column: number;
  endLine?: number;
  endColumn?: number;
  message: string;
}

export interface EditorPlace {
  line: number;
  column: number;
}

/** Décalage d'une position ligne/colonne (à partir de 1), borné au document. */
export function offsetOf(doc: EditorState["doc"], line: number, column: number): number {
  const at = doc.line(Math.min(Math.max(line, 1), doc.lines));
  return Math.min(at.from + Math.max(column - 1, 0), at.to);
}

/** Souligne les `marks` venues du cœur ; un nouveau `focus` y place le curseur. */
export function useEditorMarks(
  view: RefObject<EditorView | null>,
  label: string,
  marks: readonly EditorMark[] | undefined,
  focus: EditorPlace | undefined,
) {
  // `label` recrée l'éditeur.
  useEffect(() => {
    const editor = view.current;
    if (!editor || !marks) return;
    const { doc } = editor.state;
    const diagnostics = marks.map((mark): Diagnostic => {
      const from = offsetOf(doc, mark.line, mark.column);
      const end = offsetOf(doc, mark.endLine ?? mark.line, mark.endColumn ?? mark.column + 1);
      return { from, to: Math.max(end, from), severity: "error", message: mark.message };
    });
    editor.dispatch(setDiagnostics(editor.state, diagnostics));
  }, [view, marks, label]);

  useEffect(() => {
    const editor = view.current;
    if (!editor || !focus) return;
    const anchor = offsetOf(editor.state.doc, focus.line, focus.column);
    editor.dispatch({ selection: { anchor }, scrollIntoView: true });
    editor.focus();
  }, [view, focus]);
}
