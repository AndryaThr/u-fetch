import { syntaxTree } from "@codemirror/language";
import type { EditorState } from "@codemirror/state";

/** Endroit du curseur : clés depuis la racine ; un élément de liste vaut `"0"`. */
export interface Place {
  path: string[];
  /** Clé dont on écrit la valeur, sinon on écrit une clé. */
  value?: string;
}

const KEY = /^(?:"([^"]*)"|'([^']*)'|([^\s:#][^:#]*?))\s*:(?:\s|$)/;

/** Endroit d'un YAML, d'après l'indentation : le document peut être incomplet. */
export function yamlPlace(state: EditorState, pos: number): Place {
  const line = state.doc.lineAt(pos);
  const before = line.text.slice(0, pos - line.from);
  const path: string[] = [];
  // Colonnes des tirets de liste et de ce qui les suit.
  const parts = (text: string) => {
    const dashes: number[] = [];
    let at = text.search(/\S|$/);
    while (/^-(\s|$)/.test(text.slice(at))) {
      dashes.push(at);
      at += 1 + (text.slice(at + 1).match(/^\s*/)?.[0].length ?? 0);
    }
    return { dashes, at, key: KEY.exec(text.slice(at)) };
  };
  const nameOf = (key: RegExpExecArray) => (key[1] ?? key[2] ?? key[3])!;
  const own = parts(before);
  let column = own.at;
  // Un élément de liste peut être aligné sur la clé qui le contient.
  let aligned = false;
  const enter = (dashes: number[]) => {
    for (const dash of dashes.reverse()) {
      if (dash >= column) continue;
      path.push("0");
      column = dash;
      aligned = true;
    }
  };
  const value = own.key ? nameOf(own.key) : undefined;
  enter(own.dashes);
  for (let number = line.number - 1; number > 0 && (column > 0 || aligned); number--) {
    const { text } = state.doc.line(number);
    if (!text.trim() || text.trimStart().startsWith("#")) continue;
    const { dashes, at, key } = parts(text);
    if (key && (at < column || (aligned && at === column))) {
      path.push(nameOf(key));
      column = at;
      aligned = false;
    }
    enter(dashes);
  }
  return { path: path.reverse(), value };
}

/** Endroit d'un JSON, d'après l'arbre de syntaxe. */
export function jsonPlace(state: EditorState, pos: number): Place {
  const path: string[] = [];
  let value: string | undefined;
  let first = true;
  for (let at = syntaxTree(state).resolveInner(pos, -1); at.parent; at = at.parent) {
    if (at.name === "Property") {
      const key = at.getChild("PropertyName");
      const name = key ? state.sliceDoc(key.from + 1, key.to - 1) : "";
      const writingKey = first && (!key || pos <= key.to);
      if (first && !writingKey) value = name;
      else if (!writingKey) path.push(name);
      first = false;
    } else if (at.parent.name === "Array") {
      path.push("0");
      first = false;
    } else if (at.name === "Object") first = false;
  }
  return { path: path.reverse(), value };
}
