import { lintGutter } from "@codemirror/lint";
import type { EditorView } from "@codemirror/view";
import { useEffect, useRef, type ComponentProps } from "react";
import { useApp } from "../context";
import { useEditorMarks, type EditorMark, type EditorPlace } from "../editor/marks";
import { setVariables, variablesExtension } from "../editor/variables";
import { useVariables, useVariableScope } from "../variables/scope";
import { CodeEditor } from "./CodeEditor";

type EditorProps = ComponentProps<typeof CodeEditor>;
interface TemplateEditorProps extends Omit<EditorProps, "extensions" | "ref"> {
  collectionId: string;
  path: string;
  /** Problèmes à souligner ; absent : l'éditeur n'a pas de marge pour eux. */
  marks?: readonly EditorMark[];
  focus?: EditorPlace;
}

const withMarks = [variablesExtension, lintGutter()];

/** Éditeur d'un texte envoyé : ses `{{variables}}` sont des pastilles expliquées et complétées. */
export function TemplateEditor({
  collectionId,
  path,
  marks,
  focus,
  ...props
}: TemplateEditorProps) {
  const view = useRef<EditorView>(null);
  const { i18n } = useApp();
  const runtime = useVariableScope()?.runtime;
  const { names, describe, edit } = useVariables(collectionId, path, props.value, runtime);
  const { label } = props;
  useEffect(() => {
    view.current?.dispatch({ effects: setVariables.of({ names, describe, edit, t: i18n.t }) });
    // `label` recrée l'éditeur.
  }, [names, describe, edit, i18n, label]);
  useEditorMarks(view, label, marks, focus);
  return <CodeEditor {...props} ref={view} extensions={marks ? withMarks : variablesExtension} />;
}
