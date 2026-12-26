import { html } from "@codemirror/lang-html";
import { javascript } from "@codemirror/lang-javascript";
import { json } from "@codemirror/lang-json";
import { xml } from "@codemirror/lang-xml";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { basicSetup } from "codemirror";
import {
  useEffect,
  useEffectEvent,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type Ref,
} from "react";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { ufEditorTheme } from "../theme/codemirror";
import { preferenceExtensions, type EditorPreferences } from "./editorSettings";

export type EditorLanguage = "json" | "xml" | "html" | "javascript";

const LANGUAGES: Record<EditorLanguage, () => Extension> = { json, xml, html, javascript };
const extensionOf = (language: EditorLanguage | Extension | undefined): Extension =>
  typeof language === "string" ? LANGUAGES[language as EditorLanguage]() : (language ?? []);

/**
 * Éditeur CodeMirror 6 contrôlé : `value` fait foi, `onChange` remonte chaque
 * frappe. React ne rend que le conteneur ; CodeMirror possède son contenu.
 */
export function CodeEditor({
  value,
  language,
  label,
  readOnly = false,
  extensions = [],
  display,
  ref,
  onChange,
}: {
  value: string;
  /** Nom, ou langage déjà réglé (à garder identique entre deux rendus). */
  language?: EditorLanguage | Extension;
  label: string;
  readOnly?: boolean;
  /** Aides propres à l'appelant (complétion, diagnostics…), lues à la création. */
  extensions?: Extension;
  /** Affichage d'une réponse, à la place des réglages de l'éditeur. */
  display?: Partial<EditorPreferences>;
  /** Vue CodeMirror, pour y envoyer des effets. */
  ref?: Ref<EditorView>;
  onChange?(value: string): void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView>(null);
  const syncing = useRef(false);
  const mode = useRef(new Compartment());
  const settings = useApp().settings;
  useSignal(settings.effective);
  const preferences = settings.get<EditorPreferences>("editor");
  const preferred = useRef(new Compartment());
  const [vim, setVim] = useState<Extension>();
  const wantsVim = preferences?.vimMode === true;
  useEffect(() => {
    if (!wantsVim) return;
    let live = true;
    void import("@replit/codemirror-vim").then((mode) => live && setVim(mode.vim()));
    return () => {
      live = false;
    };
  }, [wantsVim]);
  const custom = () =>
    preferenceExtensions({ ...preferences, ...display }, wantsVim ? vim : undefined);
  const initialCustom = useEffectEvent(custom);
  const applyCustom = useEffectEvent(() =>
    view.current?.dispatch({ effects: preferred.current.reconfigure(custom()) }),
  );
  const changed = useEffectEvent((text: string) => onChange?.(text));
  const initialDoc = useEffectEvent(() => value);
  const initialMode = useEffectEvent(() => extensionOf(language));
  const initialExtensions = useEffectEvent(() => extensions);

  // Phase layout : la vue existe avant les effets des parents qui passent par `ref`.
  useLayoutEffect(() => {
    const editor = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        doc: initialDoc(),
        extensions: [
          preferred.current.of(initialCustom()),
          basicSetup,
          ufEditorTheme,
          mode.current.of(initialMode()),
          initialExtensions(),
          EditorState.readOnly.of(readOnly),
          EditorView.contentAttributes.of({
            "aria-label": label,
            spellcheck: "false",
            tabindex: "0",
          }),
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
  useImperativeHandle(ref, () => view.current!);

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

  useEffect(() => applyCustom(), [preferences, display, vim]);

  return <div ref={host} className="h-full min-h-0 overflow-hidden" data-zone="editor" />;
}
