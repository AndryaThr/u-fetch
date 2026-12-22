import {
  insertCompletionText,
  pickedCompletion,
  type Completion,
  type CompletionContext,
  type CompletionResult,
} from "@codemirror/autocomplete";
import { EditorState, StateEffect, StateField, type Extension } from "@codemirror/state";
import { Decoration, EditorView, hoverTooltip, type DecorationSet } from "@codemirror/view";
import type { ResolvedVarView } from "../bindings";

// Les positions renvoyées par Rust sont en octets UTF-8 ; CodeMirror compte en unités UTF-16.
function byteToChar(text: string, byteOffset: number | null | undefined): number {
  if (byteOffset === null || byteOffset === undefined) return 0;
  const bytes = new TextEncoder().encode(text);
  const clamped = Math.max(0, Math.min(byteOffset, bytes.length));
  return new TextDecoder().decode(bytes.subarray(0, clamped)).length;
}

function decorations(text: string, refs: readonly ResolvedVarView[]): DecorationSet {
  const ranges = [];
  for (const ref of refs) {
    const start = byteToChar(text, ref.start);
    const end = byteToChar(text, ref.end);
    if (end <= start || end > text.length) continue;
    const cls =
      ref.value === null || ref.value === undefined ? "uf-var uf-var-undefined" : "uf-var";
    ranges.push(Decoration.mark({ class: cls }).range(start, end));
  }
  return Decoration.set(ranges, true);
}

export interface VariablesView {
  /** Références du gabarit rendu, avec leurs positions. */
  refs: readonly ResolvedVarView[];
  /** Noms proposés après `{{`. */
  names: readonly string[];
  /** Texte de l'infobulle : provenance et valeur, ou « non définie ». */
  describe(reference: ResolvedVarView): string;
}

/** Remplace les variables connues de l'éditeur. */
export const setVariables = StateEffect.define<VariablesView>();

interface VariablesState extends VariablesView {
  deco: DecorationSet;
}

const field = StateField.define<VariablesState>({
  create: () => ({ refs: [], names: [], describe: (ref) => ref.name, deco: Decoration.none }),
  update(value, transaction) {
    let next = value;
    // Une frappe invalide les positions : l'aperçu asynchrone les remplace.
    if (transaction.docChanged) next = { ...value, refs: [], deco: Decoration.none };
    for (const effect of transaction.effects) {
      if (!effect.is(setVariables)) continue;
      const deco = decorations(transaction.state.doc.toString(), effect.value.refs);
      next = { ...effect.value, deco };
    }
    return next;
  },
  provide: (self) => EditorView.decorations.from(self, (state) => state.deco),
});

/** Insère le nom et ferme `}}`, sauf si l'éditeur l'a déjà fait. */
function apply(view: EditorView, completion: Completion, from: number, to: number) {
  const closed = view.state.sliceDoc(to, to + 2) === "}}";
  view.dispatch({
    ...insertCompletionText(view.state, `${completion.label}}}`, from, closed ? to + 2 : to),
    annotations: pickedCompletion.of(completion),
  });
}

/** Propose les variables connues après `{{`. */
export function completeVariables(context: CompletionContext): CompletionResult | null {
  const open = context.matchBefore(/\{\{[^{}\s]*/);
  const names = context.state.field(field, false)?.names;
  if (!open || !names?.length) return null;
  return {
    from: open.from + 2,
    options: names.map((label) => ({ label, type: "variable", apply })),
    validFor: /^[^{}\s]*$/,
  };
}

const tooltip = hoverTooltip((view, pos) => {
  const state = view.state.field(field, false);
  if (!state) return null;
  const text = view.state.doc.toString();
  for (const ref of state.refs) {
    const start = byteToChar(text, ref.start);
    const end = byteToChar(text, ref.end);
    if (pos < start || pos > end) continue;
    return {
      pos: start,
      end,
      above: true,
      create() {
        const dom = document.createElement("div");
        dom.className = "uf-var-tooltip";
        dom.textContent = state.describe(ref);
        return { dom };
      },
    };
  }
  return null;
});

/**
 * Extension CodeMirror : colore `{{nom}}`, souligne les variables non définies,
 * montre la provenance (« baseUrl ← env staging ») au survol et complète les noms.
 */
export const variablesExtension: Extension = [
  field,
  tooltip,
  EditorState.languageData.of(() => [{ autocomplete: completeVariables }]),
  EditorView.baseTheme({
    ".uf-var": { color: "var(--uf-syntax-variable)" },
    ".uf-var-undefined": {
      color: "var(--uf-color-danger)",
      textDecoration: "underline wavy var(--uf-color-danger)",
      textUnderlineOffset: "2px",
    },
    ".uf-var-tooltip": {
      maxWidth: "420px",
      padding: "4px 8px",
      border: "1px solid var(--uf-color-border)",
      borderRadius: "var(--uf-radius-md)",
      background: "var(--uf-color-bg-raised)",
      color: "var(--uf-color-fg)",
      fontFamily: "var(--uf-font-ui-family)",
      fontSize: "var(--uf-font-ui-size)",
      whiteSpace: "pre-wrap",
      overflowWrap: "anywhere",
    },
  }),
];
