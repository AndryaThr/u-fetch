import { html } from "@codemirror/lang-html";
import { javascript } from "@codemirror/lang-javascript";
import { json } from "@codemirror/lang-json";
import { xml } from "@codemirror/lang-xml";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { basicSetup } from "codemirror";
import { useEffect, useEffectEvent, useRef } from "react";
import { ufEditorTheme } from "../theme/codemirror";

export type EditorLanguage = "json" | "xml" | "html" | "javascript";

const LANGUAGES: Record<EditorLanguage, () => Extension> = { json, xml, html, javascript };
const extensionOf = (language: EditorLanguage | undefined): Extension =>
  language ? LANGUAGES[language]() : [];

/**
 * Éditeur CodeMirror 6 contrôlé : `value` fait foi, `onChange` remonte chaque
 * frappe. React ne rend que le conteneur ; CodeMirror possède son contenu.
 */
export function CodeEditor({
  value,
  language,
  label,
  readOnly = false,
  onChange,
}: {
  value: string;
  language?: EditorLanguage;
  label: string;
  readOnly?: boolean;
  onChange?(value: string): void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView>(null);
  const syncing = useRef(false);
  const mode = useRef(new Compartment());
  const changed = useEffectEvent((text: string) => onChange?.(text));
  const initialDoc = useEffectEvent(() => value);
  const initialMode = useEffectEvent(() => extensionOf(language));

  useEffect(() => {
    const editor = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        doc: initialDoc(),
        extensions: [
          basicSetup,
          ufEditorTheme,
          mode.current.of(initialMode()),
          EditorState.readOnly.of(readOnly),
          EditorView.contentAttributes.of({ "aria-label": label, spellcheck: "false" }),
          EditorView.updateListener.of((update) => {
            if (update.docChanged && !syncing.current) changed(update.state.doc.toString());
          }),
        ],
      }),
    });
    view.current = editor;
    return () => {
      editor.destroy();
      view.current = null;
    };
  }, [label, readOnly]);

  useEffect(() => {
    const editor = view.current;
    if (!editor || editor.state.doc.toString() === value) return;
    syncing.current = true;
    editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert: value } });
    syncing.current = false;
  }, [value]);

  useEffect(() => {
    view.current?.dispatch({ effects: mode.current.reconfigure(extensionOf(language)) });
  }, [language]);

  return <div ref={host} className="h-full min-h-0 overflow-hidden" data-zone="editor" />;
}
