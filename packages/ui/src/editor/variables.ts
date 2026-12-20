import { StateEffect, StateField, type Extension } from "@codemirror/state";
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

/** Remplace les références de variables affichées (positions du gabarit rendu). */
export const setVariableRefs = StateEffect.define<readonly ResolvedVarView[]>();

interface VariablesState {
  refs: readonly ResolvedVarView[];
  deco: DecorationSet;
}

/**
 * Extension CodeMirror : colore `{{nom}}`, souligne les variables non définies
 * et montre la provenance (« baseUrl ← env staging ») au survol.
 */
export function variablesExtension(label: (reference: ResolvedVarView) => string): Extension {
  const field = StateField.define<VariablesState>({
    create: () => ({ refs: [], deco: Decoration.none }),
    update(value, transaction) {
      // Une frappe invalide les positions : l'aperçu asynchrone les remplace.
      let refs = transaction.docChanged ? [] : value.refs;
      let changed = transaction.docChanged;
      for (const effect of transaction.effects) {
        if (effect.is(setVariableRefs)) {
          refs = effect.value;
          changed = true;
        }
      }
      if (!changed) return value;
      return { refs, deco: decorations(transaction.state.doc.toString(), refs) };
    },
  });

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
          dom.textContent = label(ref);
          return { dom };
        },
      };
    }
    return null;
  });

  return [
    field,
    EditorView.decorations.from(field, (state) => state.deco),
    tooltip,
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
}
