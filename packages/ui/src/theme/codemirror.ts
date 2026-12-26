//! Thème CodeMirror dérivé des jetons du plan 07 : la zone `editor` fournit la
//! police et les variables `--uf-*` suivent le schéma de couleurs actif.

import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import type { Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { tags } from "@lezer/highlight";

const theme = EditorView.theme({
  "&": {
    height: "100%",
    color: "var(--uf-color-fg)",
    backgroundColor: "var(--uf-color-bg)",
    fontSize: "var(--uf-font-editor-size)",
    fontFamily: "var(--uf-font-editor-family)",
  },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": {
    fontFamily: "var(--uf-font-editor-family)",
    fontSize: "var(--uf-font-editor-size)",
    lineHeight: "var(--uf-font-editor-line)",
    fontWeight: "var(--uf-font-editor-weight)",
  },
  ".cm-content": { caretColor: "var(--uf-color-fg)" },
  ".cm-gutters": {
    backgroundColor: "var(--uf-color-bg-subtle)",
    color: "var(--uf-color-fg-muted)",
    borderRight: "1px solid var(--uf-color-border)",
  },
  ".cm-activeLine": { backgroundColor: "var(--uf-color-bg-subtle)" },
  ".cm-activeLineGutter": { backgroundColor: "var(--uf-color-bg-hover)" },
  ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--uf-color-fg)" },
  ".cm-selectionBackground, &.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-content ::selection":
    {
      backgroundColor: "var(--uf-color-bg-selected)",
    },
  ".cm-matchingBracket": {
    backgroundColor: "var(--uf-color-bg-hover)",
    outline: "1px solid var(--uf-color-border)",
  },
  ".cm-tooltip": {
    backgroundColor: "var(--uf-color-bg-raised)",
    border: "1px solid var(--uf-color-border)",
    color: "var(--uf-color-fg)",
  },
  ".cm-tooltip-autocomplete > ul > li[aria-selected]": {
    backgroundColor: "var(--uf-color-bg-selected)",
    color: "var(--uf-color-fg)",
  },
  ".cm-panels": {
    backgroundColor: "var(--uf-color-bg-subtle)",
    color: "var(--uf-color-fg)",
  },
});

export const ufHighlight = HighlightStyle.define([
  {
    tag: [tags.keyword, tags.operatorKeyword, tags.controlKeyword, tags.definitionKeyword],
    color: "var(--uf-syntax-keyword)",
  },
  { tag: [tags.string, tags.regexp, tags.special(tags.string)], color: "var(--uf-syntax-string)" },
  { tag: [tags.number, tags.bool, tags.null, tags.atom], color: "var(--uf-syntax-number)" },
  {
    tag: [tags.comment, tags.lineComment, tags.blockComment, tags.meta],
    color: "var(--uf-syntax-comment)",
    fontStyle: "italic",
  },
  { tag: [tags.tagName], color: "var(--uf-syntax-tag)" },
  { tag: [tags.attributeName], color: "var(--uf-syntax-attribute)" },
  { tag: [tags.propertyName], color: "var(--uf-syntax-property)" },
  { tag: [tags.variableName, tags.special(tags.variableName)], color: "var(--uf-syntax-variable)" },
  {
    tag: [
      tags.function(tags.variableName),
      tags.function(tags.propertyName),
      tags.definition(tags.variableName),
    ],
    color: "var(--uf-syntax-function)",
  },
  {
    tag: [tags.punctuation, tags.bracket, tags.separator, tags.angleBracket],
    color: "var(--uf-syntax-punctuation)",
  },
  { tag: [tags.heading], color: "var(--uf-syntax-keyword)", fontWeight: "600" },
  { tag: [tags.link, tags.url], color: "var(--uf-syntax-string)" },
  { tag: [tags.emphasis], fontStyle: "italic" },
  { tag: [tags.strong], fontWeight: "600" },
  { tag: [tags.invalid], color: "var(--uf-color-danger)" },
]);

export const ufEditorTheme: Extension = [theme, syntaxHighlighting(ufHighlight)];
