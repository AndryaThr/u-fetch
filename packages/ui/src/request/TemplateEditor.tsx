import { lintGutter } from "@codemirror/lint";
import type { EditorView } from "@codemirror/view";
import { useEffect, useRef, type ComponentProps } from "react";
import { useEditorMarks, type EditorMark, type EditorPlace } from "../editor/marks";
import { setVariables, variablesExtension } from "../editor/variables";
import { CodeEditor } from "./CodeEditor";
import { useTemplate } from "./useTemplate";

type EditorProps = ComponentProps<typeof CodeEditor>;
interface TemplateEditorProps extends Omit<EditorProps, "extensions" | "ref"> {
  collectionId: string;
  path: string;
  /** Problèmes à souligner ; absent : l'éditeur n'a pas de marge pour eux. */
  marks?: readonly EditorMark[];
  focus?: EditorPlace;
}

const withMarks = [variablesExtension, lintGutter()];

/** Éditeur d'un texte envoyé : ses `{{variables}}` sont colorées, expliquées et complétées. */
export function TemplateEditor({
  collectionId,
  path,
  marks,
  focus,
  ...props
}: TemplateEditorProps) {
  const view = useRef<EditorView>(null);
  const { refs, names, describe } = useTemplate(collectionId, path, props.value);
  const { label } = props;
  useEffect(() => {
    view.current?.dispatch({ effects: setVariables.of({ refs, names, describe }) });
    // `label` recrée l'éditeur.
  }, [refs, names, describe, label]);
  useEditorMarks(view, label, marks, focus);
  return <CodeEditor {...props} ref={view} extensions={marks ? withMarks : variablesExtension} />;
}
