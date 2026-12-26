import {
  insertCompletionText,
  pickedCompletion,
  type Completion,
  type CompletionContext,
  type CompletionResult,
} from "@codemirror/autocomplete";
import { EditorState, StateEffect, StateField, type Extension } from "@codemirror/state";
import {
  Decoration,
  EditorView,
  hoverTooltip,
  ViewPlugin,
  WidgetType,
  type DecorationSet,
  type ViewUpdate,
} from "@codemirror/view";
import { tokensOf, type VariableState } from "../variables/lookup";
import type { Described } from "../variables/scope";

export interface VariablesView {
  /** Noms proposés après `{{`. */
  names: readonly string[];
  /** État, valeur et origine d'une variable. */
  describe(name: string): Described;
  /** Ouvre l'écran des variables sur celle-ci ; absent si elle ne s'y modifie pas. */
  edit(name: string): (() => void) | undefined;
  /** Textes de l'infobulle et des lecteurs d'écran. */
  t(id: string, args?: Record<string, string>): string;
}

/** Remplace les variables connues de l'éditeur. */
export const setVariables = StateEffect.define<VariablesView>();

const field = StateField.define<VariablesView>({
  create: () => ({
    names: [],
    describe: (name) => ({ state: "defined", text: name }),
    edit: () => undefined,
    t: (id) => id,
  }),
  update(value, transaction) {
    for (const effect of transaction.effects) if (effect.is(setVariables)) value = effect.value;
    return value;
  },
});

/** Pastille à la place de `{{nom}}` ; le document n'est pas touché. */
class Pill extends WidgetType {
  constructor(
    readonly name: string,
    readonly state: VariableState,
    readonly label: string,
  ) {
    super();
  }
  override eq(other: Pill) {
    return this.name === other.name && this.state === other.state && this.label === other.label;
  }
  toDOM() {
    const pill = document.createElement("span");
    pill.className = "uf-pill";
    pill.dataset.state = this.state;
    pill.setAttribute("role", "img");
    pill.setAttribute("aria-label", this.label);
    pill.textContent = this.name;
    return pill;
  }
  /** Le clic place le curseur dans la pastille, qui montre alors ses accolades. */
  override ignoreEvent() {
    return false;
  }
}

/** Jetons visibles, avec leur place dans le document. */
function visibleTokens(view: EditorView) {
  return view.visibleRanges.flatMap(({ from, to }) => {
    // Une plage visible peut couper un jeton : partir de lignes entières.
    const start = view.state.doc.lineAt(from).from;
    const end = view.state.doc.lineAt(to).to;
    return tokensOf(view.state.sliceDoc(start, end)).map((token) => ({
      name: token.name,
      start: token.start + start,
      end: token.end + start,
    }));
  });
}

function decorate(view: EditorView): DecorationSet {
  const { describe, t } = view.state.field(field);
  const { ranges } = view.state.selection;
  const seen = new Set<number>();
  return Decoration.set(
    visibleTokens(view).flatMap(({ name, start, end }) => {
      if (seen.has(start)) return [];
      seen.add(start);
      const { state } = describe(name);
      // Le curseur touche la variable : ses accolades reviennent pour l'éditer.
      if (view.hasFocus && ranges.some((range) => range.from <= end && range.to >= start))
        return [Decoration.mark({ class: `uf-var uf-var-${state}` }).range(start, end)];
      const spoken = t("variables-pill", { name });
      const label = state === "defined" ? spoken : `${spoken}, ${t(`variables-state-${state}`)}`;
      return [Decoration.replace({ widget: new Pill(name, state, label) }).range(start, end)];
    }),
    true,
  );
}

const pills = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = decorate(view);
    }
    update(update: ViewUpdate) {
      const known = update.startState.field(field) !== update.state.field(field);
      if (
        known ||
        update.docChanged ||
        update.selectionSet ||
        update.viewportChanged ||
        update.focusChanged
      )
        this.decorations = decorate(update.view);
    }
  },
  { decorations: (plugin) => plugin.decorations },
);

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
  const { describe, edit, t } = view.state.field(field);
  const token = visibleTokens(view).find(({ start, end }) => start <= pos && pos <= end);
  if (!token) return null;
  return {
    pos: token.start,
    end: token.end,
    above: true,
    create() {
      const { state, text } = describe(token.name);
      const dom = document.createElement("div");
      dom.className = "uf-var-tooltip";
      dom.append(document.createElement("p"));
      dom.firstElementChild!.textContent = text;
      const open = edit(token.name);
      if (open) {
        const button = document.createElement("button");
        button.type = "button";
        button.textContent = t(state === "undefined" ? "variables-create" : "variables-edit");
        button.addEventListener("click", open);
        dom.append(button);
      }
      return { dom };
    },
  };
});

/**
 * Extension CodeMirror : `{{nom}}` devient une pastille (définie, secrète, dynamique ou
 * non définie), avec sa valeur et son origine au survol ; `{{` propose les noms.
 */
export const variablesExtension: Extension = [
  field,
  pills,
  tooltip,
  EditorState.languageData.of(() => [{ autocomplete: completeVariables }]),
];
