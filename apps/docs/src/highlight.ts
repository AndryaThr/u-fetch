import { cssLanguage } from "@codemirror/lang-css";
import { htmlLanguage } from "@codemirror/lang-html";
import { javascriptLanguage, typescriptLanguage } from "@codemirror/lang-javascript";
import { jsonLanguage } from "@codemirror/lang-json";
import { xmlLanguage } from "@codemirror/lang-xml";
import { yamlLanguage } from "@codemirror/lang-yaml";
import type { Language } from "@codemirror/language";
import { highlightCode, tagHighlighter, tags as t } from "@lezer/highlight";

// Mêmes grammaires que l'éditeur de l'application ; les couleurs sont ses jetons `--uf-syntax-*`.
const LANGUAGES: Record<string, Language> = {
  css: cssLanguage,
  html: htmlLanguage,
  js: javascriptLanguage,
  javascript: javascriptLanguage,
  ts: typescriptLanguage,
  json: jsonLanguage,
  jsonc: javascriptLanguage,
  xml: xmlLanguage,
  yaml: yamlLanguage,
  yml: yamlLanguage,
};

const CLASSES = tagHighlighter([
  { tag: [t.string, t.special(t.string), t.regexp], class: "sy-string" },
  { tag: [t.number, t.bool, t.null], class: "sy-number" },
  { tag: [t.keyword, t.operatorKeyword, t.modifier], class: "sy-keyword" },
  { tag: [t.propertyName, t.definition(t.propertyName)], class: "sy-property" },
  { tag: t.comment, class: "sy-comment" },
  { tag: t.tagName, class: "sy-tag" },
  { tag: t.attributeName, class: "sy-attribute" },
  { tag: [t.function(t.variableName), t.function(t.propertyName)], class: "sy-function" },
]);

export const escapeHtml = (text: string) =>
  text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");

const span = (name: string, text: string) => `<span class="${name}">${escapeHtml(text)}</span>`;

/** Terminal : la commande, ses options, ses textes et ses commentaires. */
function shell(code: string): string {
  return code
    .split("\n")
    .map((line) => {
      let first = true;
      return line.replace(
        /(#.*$)|("[^"]*"|'[^']*')|(--?[A-Za-z][\w-]*)|([^\s"'#]+)|(\s+|.)/g,
        (all, comment, string, option, word) => {
          if (comment) return span("sy-comment", all);
          if (string) return span("sy-string", all);
          if (option) return span("sy-attribute", all);
          if (!word) return escapeHtml(all);
          const command = first;
          first = /^(\||&&|;)$/.test(all);
          return command ? span("sy-function", all) : escapeHtml(all);
        },
      );
    })
    .join("\n");
}

/** HTML coloré d'un bloc de code ; un langage inconnu reste en texte simple. */
export function highlight(code: string, name: string): string {
  if (/^(sh|bash|shell|console|powershell|ps1)$/.test(name)) return shell(code);
  const language = LANGUAGES[name];
  if (!language) return escapeHtml(code);
  let html = "";
  highlightCode(
    code,
    language.parser.parse(code),
    CLASSES,
    (text, classes) => (html += classes ? span(classes, text) : escapeHtml(text)),
    () => (html += "\n"),
  );
  return html;
}
