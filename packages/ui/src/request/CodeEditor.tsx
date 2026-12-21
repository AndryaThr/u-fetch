import { html } from "@codemirror/lang-html";
import { javascript } from "@codemirror/lang-javascript";
import { json } from "@codemirror/lang-json";
import { xml } from "@codemirror/lang-xml";
import {
  autocompletion,
  type Completion,
  type CompletionContext,
  type CompletionResult,
} from "@codemirror/autocomplete";
import { lintGutter, linter, type Diagnostic as CodeDiagnostic } from "@codemirror/lint";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { basicSetup } from "codemirror";
import { createEffect, onCleanup, onMount } from "solid-js";
import type { ResolvedVarView, ScriptDiagnostic } from "../bindings";
import { setVariableRefs, variablesExtension } from "../editor/variables";
import { ufEditorTheme } from "../theme/codemirror";

export type EditorLanguage = "json" | "xml" | "html" | "javascript";

function languageExtension(language: EditorLanguage | undefined): Extension {
  switch (language) {
    case "json":
      return json();
    case "xml":
      return xml();
    case "html":
      return html();
    case "javascript":
      return javascript();
    default:
      return [];
  }
}

/**
 * Éditeur CodeMirror 6 contrôlé : `value` fait foi, `onChange` remonte chaque
 * frappe. Le thème vient des variables `--uf-*` (schéma de couleurs actif).
 */
export function CodeEditor(props: {
  value: string;
  language?: EditorLanguage;
  label: string;
  readOnly?: boolean;
  /** Références de variables du gabarit affiché (coloration, infobulle). */
  variableRefs?: readonly ResolvedVarView[];
  /** Texte de l'infobulle d'une variable (provenance ou « non définie »). */
  variableLabel?: (reference: ResolvedVarView) => string;
  /** Complétions du langage (API `pm.*` et `uf.*` des scripts). */
  completions?: readonly Completion[];
  /** Vérifie la syntaxe et rend des diagnostics (sans exécuter le code). */
  lint?: (code: string) => Promise<readonly ScriptDiagnostic[]>;
  onChange(value: string): void;
}) {
  let host: HTMLDivElement | undefined;
  let view: EditorView | undefined;
  let internal = false;
  const language = new Compartment();
  const editable = new Compartment();
  const editableExtension = (readOnly: boolean): Extension => [
    EditorState.readOnly.of(readOnly),
    EditorView.editable.of(!readOnly),
  ];

  onMount(() => {
    const completion = props.completions?.length
      ? autocompletion({
          override: [
            (context: CompletionContext): CompletionResult | null => {
              const word = context.matchBefore(/[\w$.]*/);
              if (!word || (word.from === word.to && !context.explicit)) return null;
              return {
                from: word.from,
                options: props.completions ?? [],
                validFor: /^[\w$.]*$/,
              };
            },
          ],
        })
      : [];
    const checking = props.lint
      ? [
          lintGutter(),
          linter(
            async (view): Promise<CodeDiagnostic[]> => {
              const diagnostics = await props.lint?.(view.state.doc.toString());
              return (diagnostics ?? []).map((diagnostic) => {
                const wanted = Math.min(Math.max(diagnostic.line ?? 1, 1), view.state.doc.lines);
                const line = view.state.doc.line(wanted);
                return {
                  from: line.from,
                  to: line.to,
                  severity: "error" as const,
                  message: diagnostic.message,
                };
              });
            },
            { delay: 450 },
          ),
        ]
      : [];
    view = new EditorView({
      parent: host!,
      state: EditorState.create({
        doc: props.value,
        extensions: [
          basicSetup,
          ufEditorTheme,
          variablesExtension((reference) => props.variableLabel?.(reference) ?? reference.name),
          language.of(languageExtension(props.language)),
          completion,
          checking,
          editable.of(editableExtension(props.readOnly === true)),
          EditorView.contentAttributes.of({ "aria-label": props.label, spellcheck: "false" }),
          EditorView.updateListener.of((update) => {
            if (update.docChanged && !internal) props.onChange(update.state.doc.toString());
          }),
        ],
      }),
    });
    view.dispatch({ effects: setVariableRefs.of(props.variableRefs ?? []) });
  });

  createEffect(() => {
    const refs = props.variableRefs ?? [];
    view?.dispatch({ effects: setVariableRefs.of(refs) });
  });

  createEffect(() => {
    const value = props.value;
    if (!view || view.state.doc.toString() === value) return;
    internal = true;
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: value } });
    internal = false;
  });
  createEffect(() => {
    const next = props.language;
    view?.dispatch({ effects: language.reconfigure(languageExtension(next)) });
  });
  createEffect(() => {
    const readOnly = props.readOnly === true;
    view?.dispatch({ effects: editable.reconfigure(editableExtension(readOnly)) });
  });
  onCleanup(() => view?.destroy());

  return <div class="uf-code-editor" data-zone="editor" ref={(el) => (host = el)} />;
}
