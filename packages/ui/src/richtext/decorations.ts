import { html } from "@codemirror/lang-html";
import { javascript } from "@codemirror/lang-javascript";
import { json } from "@codemirror/lang-json";
import { xml } from "@codemirror/lang-xml";
import { yaml } from "@codemirror/lang-yaml";
import type { Parser } from "@lezer/common";
import { highlightTree } from "@lezer/highlight";
import { Extension } from "@tiptap/core";
import type { Node } from "@tiptap/pm/model";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import { StyleModule } from "style-mod";
import { ufHighlight } from "../theme/codemirror";
import { tokensOf } from "../variables/lookup";

const PARSERS: Record<string, () => Parser> = {
  json: () => json().language.parser,
  js: () => javascript().language.parser,
  javascript: () => javascript().language.parser,
  ts: () => javascript({ typescript: true }).language.parser,
  typescript: () => javascript({ typescript: true }).language.parser,
  xml: () => xml().language.parser,
  html: () => html().language.parser,
  yaml: () => yaml().language.parser,
  yml: () => yaml().language.parser,
};
/** Au-delà, un bloc de code reste d'une seule couleur : la frappe doit suivre. */
const MAX_COLORED = 20_000;

function decorate(doc: Node): DecorationSet {
  const out: Decoration[] = [];
  doc.descendants((node, pos) => {
    if (node.type.name === "codeBlock") {
      const [name = ""] = String(node.attrs.language ?? "")
        .toLowerCase()
        .split(" ");
      const parser = PARSERS[name]?.();
      const text = node.textContent;
      if (parser && text.length <= MAX_COLORED)
        highlightTree(parser.parse(text), ufHighlight, (from, to, cls) =>
          out.push(Decoration.inline(pos + 1 + from, pos + 1 + to, { class: cls })),
        );
      return false;
    }
    if (node.isText)
      for (const { start, end } of tokensOf(node.text ?? ""))
        out.push(Decoration.inline(pos + start, pos + end, { class: "uf-var" }));
    return true;
  });
  return DecorationSet.create(doc, out);
}

/** Couleurs du code et des variables ; le document n'est pas touché. */
export const Colors = Extension.create({
  name: "colors",
  addProseMirrorPlugins() {
    if (ufHighlight.module) StyleModule.mount(document, ufHighlight.module);
    const key = new PluginKey<DecorationSet>("colors");
    return [
      new Plugin({
        key,
        state: {
          init: (_, { doc }) => decorate(doc),
          apply: (tr, value) => (tr.docChanged ? decorate(tr.doc) : value),
        },
        props: { decorations: (state) => key.getState(state) },
      }),
    ];
  },
});
