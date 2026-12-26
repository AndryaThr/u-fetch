import { getSchema } from "@tiptap/core";
import { Fragment, type Mark, type Node, type Schema } from "@tiptap/pm/model";
import type * as Md from "mdast";
import { fromMarkdown } from "mdast-util-from-markdown";
import { gfmFromMarkdown, gfmToMarkdown } from "mdast-util-gfm";
import { defaultHandlers, toMarkdown, type Handle } from "mdast-util-to-markdown";
import { gfm } from "micromark-extension-gfm";
import { tokensOf } from "../variables/lookup";
import { extensions } from "./schema";

const parse = (text: string): Md.Root =>
  fromMarkdown(text, { extensions: [gfm()], mdastExtensions: [gfmFromMarkdown()] });

/** Un `{{nom_de_variable}}` ne se voit ajouter aucun échappement. */
const text: Handle = (node: Md.Text, parent, state, info) =>
  tokensOf(node.value).reduce(
    (out, { name }) =>
      out.replace(/\{\{((?:\\.|[^{}\\])+)\}\}/g, (token, inner: string) =>
        inner.replace(/\\(.)/g, "$1").trim() === name ? token.replace(/\\(.)/g, "$1") : token,
      ),
    defaultHandlers.text(node, parent, state, info),
  );

const write = (blocks: Md.RootContent[]): string =>
  toMarkdown(
    { type: "root", children: blocks },
    {
      extensions: [gfmToMarkdown({ tablePipeAlign: false })],
      handlers: { text },
      bullet: "-",
      emphasis: "*",
      rule: "-",
      listItemIndent: "one",
    },
  ).trimEnd();

/** Arbre réduit à son sens : ni positions, ni retours à la ligne sans effet. */
function meaning(node: Md.Nodes): unknown {
  const { position: _p, data: _d, ...rest } = node as Md.Nodes & Record<string, unknown>;
  const out: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(rest))
    if (key !== "children" && key !== "spread" && value !== null && value !== undefined)
      out[key] = value;
  if (node.type === "text") out.value = node.value.replace(/\s+/g, " ");
  if ("children" in node) {
    const children: Record<string, unknown>[] = [];
    for (const child of node.children) {
      const next = meaning(child) as Record<string, unknown>;
      const last = children.at(-1);
      if (last?.type === "text" && next.type === "text")
        last.value = `${String(last.value)}${String(next.value)}`.replace(/\s+/g, " ");
      else children.push(next);
    }
    out.children = children;
  }
  return out;
}
const same = (a: Md.Nodes, b: Md.Nodes) =>
  JSON.stringify(meaning(a)) === JSON.stringify(meaning(b));

// --- Markdown → document ---------------------------------------------------

class Reader {
  constructor(
    readonly schema: Schema,
    readonly source: string,
  ) {}

  slice(node: Md.Nodes) {
    return this.source.slice(node.position!.start.offset, node.position!.end.offset);
  }
  make(type: string, attrs: Record<string, unknown> | null, content?: Node[]) {
    return this.schema.nodes[type]!.create(attrs, content);
  }

  inline(nodes: readonly Md.PhrasingContent[], marks: readonly Mark[] = []): Node[] {
    const within = (node: Md.Parents, type: string, attrs?: Record<string, unknown>) =>
      this.inline(node.children as Md.PhrasingContent[], [
        ...marks,
        this.schema.marks[type]!.create(attrs),
      ]);
    return nodes.flatMap((node): Node[] => {
      switch (node.type) {
        case "text": {
          const value = node.value.replace(/\s*\n\s*/g, " ");
          return value ? [this.schema.text(value, marks)] : [];
        }
        case "inlineCode":
          return [this.schema.text(node.value, [...marks, this.schema.marks.code!.create()])];
        case "strong":
          return within(node, "bold");
        case "emphasis":
          return within(node, "italic");
        case "delete":
          return within(node, "strike");
        case "link":
          return within(node, "link", { href: node.url, title: node.title });
        case "break":
          return [this.make("hardBreak", null)];
        default:
          return [this.schema.nodes.rawInline!.create({ source: this.slice(node) }, null, marks)];
      }
    });
  }

  blocks(nodes: readonly Md.Nodes[]): Node[] {
    return nodes.map((node) => this.block(node));
  }
  /** Une case ou un élément de liste commence toujours par un paragraphe, même vide. */
  body(nodes: readonly Md.Nodes[]): Node[] {
    return nodes[0]?.type === "paragraph"
      ? this.blocks(nodes)
      : [this.make("paragraph", null), ...this.blocks(nodes)];
  }

  block(node: Md.Nodes): Node {
    switch (node.type) {
      case "paragraph":
        return this.make("paragraph", null, this.inline(node.children));
      case "heading":
        return this.make("heading", { level: node.depth }, this.inline(node.children));
      case "blockquote":
        return this.make("blockquote", null, this.blocks(node.children));
      case "thematicBreak":
        return this.make("horizontalRule", null);
      case "code":
        return this.make(
          "codeBlock",
          { language: [node.lang, node.meta].filter(Boolean).join(" ") || null },
          node.value ? [this.schema.text(node.value)] : [],
        );
      case "list": {
        const task = typeof node.children[0]?.checked === "boolean";
        const items = node.children.map((item) =>
          this.make(
            task ? "taskItem" : "listItem",
            task ? { checked: item.checked === true } : null,
            this.body(item.children),
          ),
        );
        if (task) return this.make("taskList", null, items);
        return node.ordered
          ? this.make("orderedList", { start: node.start ?? 1 }, items)
          : this.make("bulletList", null, items);
      }
      case "table":
        return this.make(
          "table",
          null,
          node.children.map((row, index) =>
            this.make(
              "tableRow",
              null,
              row.children.map((cell, column) =>
                this.make(
                  index ? "tableCell" : "tableHeader",
                  { align: node.align?.[column] ?? null },
                  [this.make("paragraph", null, this.inline(cell.children))],
                ),
              ),
            ),
          ),
        );
      default:
        return this.make("rawBlock", { source: this.slice(node) });
    }
  }
}

// --- Document → markdown ---------------------------------------------------

const MARKS: Record<string, "strong" | "emphasis" | "delete"> = {
  bold: "strong",
  italic: "emphasis",
  strike: "delete",
};

/** Suite de nœuds à marques → arbre : la marque qui dure le plus englobe les autres. */
function phrasing(nodes: readonly Node[], done: readonly Mark[] = []): Md.PhrasingContent[] {
  const out: Md.PhrasingContent[] = [];
  for (let i = 0; i < nodes.length;) {
    const node = nodes[i]!;
    const run = (mark: Mark) => {
      let end = i + 1;
      while (end < nodes.length && mark.isInSet(nodes[end]!.marks)) end++;
      return end;
    };
    const marks = node.marks.filter((mark) => mark.type.name !== "code" && !mark.isInSet(done));
    const outer = marks.reduce<Mark | undefined>(
      (best, mark) => (best && run(best) >= run(mark) ? best : mark),
      undefined,
    );
    if (!outer) {
      out.push(leaf(node));
      i++;
      continue;
    }
    const end = run(outer);
    const children = phrasing(nodes.slice(i, end), [...done, outer]);
    const type = MARKS[outer.type.name];
    if (type) out.push(...hoist(children, (inner) => ({ type, children: inner })));
    else
      out.push({
        type: "link",
        url: String(outer.attrs.href ?? ""),
        title: (outer.attrs.title as string | null) ?? null,
        children,
      });
    i = end;
  }
  return out;
}

/** Contenu d'un bloc : une espace en fin de ligne n'y a pas de sens. */
function content(node: Node): Md.PhrasingContent[] {
  const out = phrasing(childrenOf(node));
  for (const [index, trim] of [
    [0, (text: string) => text.trimStart()],
    [-1, (text: string) => text.trimEnd()],
  ] as const) {
    const edge = out.at(index);
    if (edge?.type !== "text") continue;
    const value = trim(edge.value);
    out.splice(index, 1, ...(value ? [{ ...edge, value }] : []));
  }
  return out;
}

/** Une espace au bord d'une marque la rendrait sans effet : elle en sort. */
function hoist(
  children: Md.PhrasingContent[],
  wrap: (inner: Md.PhrasingContent[]) => Md.PhrasingContent,
): Md.PhrasingContent[] {
  const inner = [...children];
  const edge = (index: 0 | -1) => {
    const node = inner.at(index);
    if (node?.type !== "text") return [];
    const value = index ? node.value.trimEnd() : node.value.trimStart();
    if (value === node.value) return [];
    const space = index
      ? node.value.slice(value.length)
      : node.value.slice(0, -value.length || undefined);
    inner.splice(index, 1, ...(value ? [{ ...node, value }] : []));
    return [{ type: "text" as const, value: space }];
  };
  const before = edge(0);
  const after = edge(-1);
  return [...before, ...(inner.length ? [wrap(inner)] : []), ...after];
}

function leaf(node: Node): Md.PhrasingContent {
  if (node.type.name === "hardBreak") return { type: "break" };
  if (node.type.name === "rawInline") return { type: "html", value: String(node.attrs.source) };
  return node.marks.some((mark) => mark.type.name === "code")
    ? { type: "inlineCode", value: node.text ?? "" }
    : { type: "text", value: node.text ?? "" };
}

const childrenOf = (node: Node): Node[] =>
  Array.from({ length: node.childCount }, (_, i) => node.child(i));
const isEmpty = (node: Node) => node.type.name === "paragraph" && node.childCount === 0;

function blocksOf(node: Node): Md.BlockContent[] {
  return childrenOf(node)
    .filter((child) => !isEmpty(child))
    .map((child) => blockOf(child) as Md.BlockContent);
}

function blockOf(node: Node): Md.RootContent {
  const list = (ordered: boolean, start: number | null, task: boolean): Md.List => ({
    type: "list",
    ordered,
    start,
    spread: false,
    children: childrenOf(node).map((item) => ({
      type: "listItem",
      spread: false,
      checked: task ? item.attrs.checked === true : null,
      children: blocksOf(item),
    })),
  });
  switch (node.type.name) {
    case "heading":
      return {
        type: "heading",
        depth: node.attrs.level as Md.Heading["depth"],
        children: content(node),
      };
    case "blockquote":
      return { type: "blockquote", children: blocksOf(node) };
    case "horizontalRule":
      return { type: "thematicBreak" };
    case "codeBlock": {
      const [lang, ...meta] = String(node.attrs.language ?? "").split(" ");
      return {
        type: "code",
        lang: lang || null,
        meta: meta.join(" ") || null,
        value: node.textContent,
      };
    }
    case "bulletList":
      return list(false, null, false);
    case "orderedList":
      return list(true, Number(node.attrs.start ?? 1), false);
    case "taskList":
      return list(false, null, true);
    case "table": {
      const rows = childrenOf(node).map(childrenOf);
      return {
        type: "table",
        align: rows[0]?.map((cell) => (cell.attrs.align as Md.AlignType) ?? null) ?? [],
        children: rows.map((cells) => ({
          type: "tableRow",
          children: cells.map((cell) => ({
            type: "tableCell",
            // Une cellule markdown tient sur une ligne.
            children: phrasing(
              childrenOf(cell)
                .flatMap((block, index) =>
                  index ? [node.type.schema.text(" "), ...childrenOf(block)] : childrenOf(block),
                )
                .map((child) =>
                  child.type.name === "hardBreak" ? node.type.schema.text(" ") : child,
                ),
            ),
          })),
        })),
      };
    }
    case "rawBlock":
      return { type: "html", value: String(node.attrs.source) };
    default:
      return { type: "paragraph", children: content(node) };
  }
}

// --- Fichier ouvert --------------------------------------------------------

/** Texte d'origine d'un bloc, et ce qui le séparait du suivant. */
interface Origin {
  source: string;
  gap: string;
  next?: Node;
}

export interface MarkdownDocument {
  doc: Node;
  /** Markdown du document modifié ; un bloc intact garde ses octets. */
  write(doc: Node): string;
}

/** Schéma du document, sans éditeur (tests, lecture). */
export const richSchema = () => getSchema(extensions);

/** Nœud d'un bloc, seulement s'il redonne le même markdown ; sinon, le bloc brut. */
function readBlock(reader: Reader, node: Md.RootContent): Node {
  try {
    const block = reader.block(node);
    block.check();
    const [again, ...rest] = parse(write([blockOf(block)])).children;
    if (again && !rest.length && same(again, node)) return block;
  } catch {
    // Contenu que le schéma refuse : bloc brut.
  }
  return reader.make("rawBlock", { source: reader.slice(node) });
}

/**
 * Ouvre un markdown sans rien en perdre : chaque bloc garde son texte d'origine tant
 * qu'il n'est pas modifié (ProseMirror garde l'identité d'un nœud intact), et un bloc
 * que l'éditeur rendrait autrement est montré brut.
 */
export function openMarkdown(schema: Schema, source: string): MarkdownDocument {
  const reader = new Reader(schema, source);
  const origins = new WeakMap<Node, Origin>();
  const tree = parse(source).children;
  const nodes = tree.map((node) => readBlock(reader, node));
  tree.forEach((node, index) => {
    const end = node.position!.end.offset;
    const next = tree[index + 1];
    origins.set(nodes[index]!, {
      source: reader.slice(node),
      gap: next ? source.slice(end, next.position!.start.offset) : "",
      next: nodes[index + 1],
    });
  });
  const lead = source.slice(0, tree[0]?.position?.start.offset ?? 0);
  const tail = tree.length ? source.slice(tree.at(-1)!.position!.end.offset) : "";
  const doc = schema.topNodeType.create(
    null,
    nodes.length ? Fragment.fromArray(nodes) : schema.nodes.paragraph!.create(),
  );
  return {
    doc,
    write(changed) {
      if (changed === doc) return source;
      let out = lead;
      let last: Origin | undefined;
      let fresh: Node[] = [];
      const flush = () => {
        if (!fresh.length) return;
        if (out !== lead) out += "\n\n";
        out += write(fresh.map(blockOf));
        fresh = [];
        last = undefined;
      };
      for (const node of childrenOf(changed)) {
        if (isEmpty(node)) continue;
        const origin = origins.get(node);
        if (!origin) {
          fresh.push(node);
          continue;
        }
        flush();
        if (out !== lead) out += last?.next === node ? last.gap : "\n\n";
        out += origin.source;
        last = origin;
      }
      flush();
      return out === lead ? "" : out + tail;
    },
  };
}

/** Markdown collé → nœuds, pour l'insérer à la place du curseur. */
export const readMarkdown = (schema: Schema, source: string) =>
  openMarkdown(schema, source).doc.content;
