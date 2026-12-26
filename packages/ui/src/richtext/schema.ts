import { mergeAttributes, Node } from "@tiptap/core";
import { Code } from "@tiptap/extension-code";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import { TableKit } from "@tiptap/extension-table";
import StarterKit from "@tiptap/starter-kit";

/** Markdown que l'éditeur ne sait pas représenter : montré tel quel, réécrit tel quel. */
const raw = (name: string, inline: boolean) =>
  Node.create({
    name,
    group: inline ? "inline" : "block",
    inline,
    atom: true,
    addAttributes: () => ({ source: { default: "", rendered: false } }),
    // Jamais lu depuis un collage : seul un fichier ouvert en crée.
    renderHTML: ({ node, HTMLAttributes }) => [
      inline ? "code" : "pre",
      mergeAttributes(HTMLAttributes, { class: "uf-raw" }),
      node.attrs.source as string,
    ],
    renderText: ({ node }) => node.attrs.source as string,
  });

/** Un lien de document mène au web, à un courriel, ou à un élément de la collection. */
export const isSafeLink = (url: string) => /^(https?:\/\/|mailto:|#item:)/i.test(url);

/** Ce qu'un texte peut contenir ; tout y a son équivalent en markdown. */
export const extensions = [
  StarterKit.configure({
    code: false,
    // Le markdown n'a pas de souligné.
    underline: false,
    link: {
      openOnClick: false,
      defaultProtocol: "https",
      isAllowedUri: (url) => isSafeLink(url),
      shouldAutoLink: (url) => /^https?:\/\//i.test(url),
      HTMLAttributes: { target: null, rel: null, class: null },
    },
  }),
  // Le code en gras ou dans un lien est courant dans une documentation.
  Code.extend({ excludes: "" }),
  TaskList,
  TaskItem.configure({ nested: true }),
  TableKit.configure({ table: { resizable: false } }),
  raw("rawBlock", false),
  raw("rawInline", true),
];
