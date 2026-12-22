import type { EditorView } from "@codemirror/view";
import { useEffect, useRef, type ComponentProps } from "react";
import { setVariables, variablesExtension } from "../editor/variables";
import { CodeEditor } from "./CodeEditor";
import { useTemplate } from "./useTemplate";

type EditorProps = ComponentProps<typeof CodeEditor>;
interface TemplateEditorProps extends Omit<EditorProps, "extensions" | "ref"> {
  collectionId: string;
  path: string;
}

/** Éditeur d'un texte envoyé : ses `{{variables}}` sont colorées, expliquées et complétées. */
export function TemplateEditor({ collectionId, path, ...props }: TemplateEditorProps) {
  const view = useRef<EditorView>(null);
  const { refs, names, describe } = useTemplate(collectionId, path, props.value);
  const { label } = props;
  useEffect(() => {
    view.current?.dispatch({ effects: setVariables.of({ refs, names, describe }) });
    // `label` recrée l'éditeur.
  }, [refs, names, describe, label]);
  return <CodeEditor {...props} ref={view} extensions={variablesExtension} />;
}
