import { json } from "@codemirror/lang-json";
import { indentUnit, language as languageFacet } from "@codemirror/language";
import { EditorSelection, EditorState, Prec, type Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";

/** Catégorie `editor` des paramètres (plan 09). */
export interface EditorPreferences {
  tabSize?: number;
  insertSpaces?: boolean;
  wordWrap?: boolean;
  vimMode?: boolean;
  closeBrackets?: boolean;
  formatJsonOnPaste?: boolean;
  /** Absent des paramètres de l'éditeur : seules les réponses peuvent les masquer. */
  lineNumbers?: boolean;
}

const JSON_NAME = json().language.name;

/** Un objet ou un tableau JSON collé arrive mis en forme. */
const formatPaste = (unit: string) =>
  EditorView.domEventHandlers({
    paste(event, view) {
      const text = event.clipboardData?.getData("text/plain") ?? "";
      const { state } = view;
      if (state.readOnly || state.facet(languageFacet)?.name !== JSON_NAME) return false;
      let value: unknown;
      try {
        value = JSON.parse(text);
      } catch {
        return false;
      }
      if (value === null || typeof value !== "object") return false;
      event.preventDefault();
      const pretty = JSON.stringify(value, null, unit);
      view.dispatch(
        state.changeByRange(({ from, to }) => ({
          changes: { from, to, insert: pretty },
          range: EditorSelection.cursor(from + pretty.length),
        })),
        { userEvent: "input.paste", scrollIntoView: true },
      );
      return true;
    },
  });

/** Extensions de ces paramètres ; `vim`, chargé à la demande, vient de l'appelant. */
export function preferenceExtensions(preferences: EditorPreferences, vim?: Extension): Extension {
  const { tabSize = 2, insertSpaces = true } = preferences;
  const unit = insertSpaces ? " ".repeat(tabSize) : "\t";
  return [
    vim ? Prec.highest(vim) : [],
    EditorState.tabSize.of(tabSize),
    indentUnit.of(unit),
    preferences.wordWrap ? EditorView.lineWrapping : [],
    preferences.lineNumbers === false
      ? EditorView.theme({ ".cm-lineNumbers": { display: "none !important" } })
      : [],
    // `basicSetup` ferme les parenthèses : une liste vide l'en empêche.
    preferences.closeBrackets === false
      ? Prec.highest(EditorState.languageData.of(() => [{ closeBrackets: { brackets: [] } }]))
      : [],
    preferences.formatJsonOnPaste ? formatPaste(unit) : [],
  ];
}
