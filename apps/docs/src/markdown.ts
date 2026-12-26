import { posix } from "node:path";
import { micromark } from "micromark";
import { gfm, gfmHtml } from "micromark-extension-gfm";
import { escapeHtml, highlight } from "./highlight";
import { href } from "./pages";
import { CONTACT, TEXT, type Lang } from "./text";

/** En-tête d'un fichier de contenu, entre deux lignes `---`. */
export interface Meta {
  /** Deux ou trois phrases : l'encadré « En bref » et la description de la page. */
  summary?: string;
  badge?: keyof (typeof TEXT)["en"]["docs"]["badges"];
  /** Pages de « Et ensuite ? ». */
  next: string[];
}

export interface Heading {
  id: string;
  title: string;
  level: number;
}

export function splitMeta(source: string): { meta: Meta; markdown: string } {
  const found = /^---\r?\n([\s\S]*?)\r?\n---\r?\n/.exec(source);
  const meta: Meta = { next: [] };
  if (!found) return { meta, markdown: source };
  for (const line of found[1]!.split(/\r?\n/)) {
    const [, key, value] = /^(\w+): (.+)$/.exec(line) ?? [];
    if (key === "summary") meta.summary = value;
    else if (key === "badge" && value! in TEXT.en.docs.badges) meta.badge = value as Meta["badge"];
    else if (key === "next") meta.next = value!.split(", ");
    else throw new Error(`en-tête de page inconnu : ${line}`);
  }
  return { meta, markdown: source.slice(found[0].length) };
}

/** Texte d'un fragment HTML. */
export const plain = (html: string) =>
  html
    .replace(/<[^>]*>/g, " ")
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&amp;", "&")
    .replace(/\s+/g, " ")
    .trim();

const icon = (name: string) => `<svg class="i" aria-hidden="true"><use href="#i-${name}"/></svg>`;

const CALLOUTS = ["tip", "info", "warning", "danger", "prerequisites", "success"] as const;
type Callout = (typeof CALLOUTS)[number];

/** Bloc de code : barre avec son titre, bouton de copie montré par le script de la page. */
function codeBlock(lang: Lang, info: string, escaped: string): string {
  const [name = "", title = ""] = info.split(":").map(decodeURIComponent);
  const code = escaped
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&amp;", "&")
    .replace(/\n$/, "");
  const label = title || (/^(sh|bash|shell|console)$/.test(name) ? "terminal" : name);
  return (
    `<figure class="code"><figcaption>${escapeHtml(label)}` +
    `<button type="button" data-copy hidden aria-label="${TEXT[lang].docs.copyCode}" title="${TEXT[lang].docs.copyCode}">${icon("copy")}</button></figcaption>` +
    `<pre tabindex="0"><code>${highlight(code, name)}</code></pre></figure>`
  );
}

/** Blocs `:::nom titre` … `:::`, qui peuvent s'emboîter. Les blocs de code sont laissés tels quels. */
function blocks(markdown: string, render: (kind: string, title: string, body: string) => string) {
  const out: string[] = [];
  const open: { kind: string; title: string; lines: string[] }[] = [];
  const push = (line: string) => (open.at(-1)?.lines ?? out).push(line);
  let fence = "";
  for (const line of markdown.split(/\r?\n/)) {
    const mark = /^\s*(`{3,}|~{3,})/.exec(line)?.[1];
    if (mark && (!fence || mark.startsWith(fence))) fence = fence ? "" : mark;
    const start = !fence && /^:::(\w+)(?: (.+))?$/.exec(line);
    if (start) open.push({ kind: start[1]!, title: start[2] ?? "", lines: [] });
    else if (!fence && line === ":::") {
      const done = open.pop();
      if (!done) throw new Error("« ::: » sans bloc ouvert");
      // Lignes vides autour : le HTML obtenu est un bloc à part pour micromark.
      push("");
      push(render(done.kind, done.title, done.lines.join("\n")));
      push("");
    } else push(line);
  }
  if (open.length > 0) throw new Error(`bloc « ::: » jamais fermé : ${open[0]!.kind}`);
  return out.join("\n");
}

/** HTML d'une page, ses titres, et si elle a des étapes à cocher. */
export function toHtml(markdown: string, lang: Lang, file: string) {
  const text = TEXT[lang].docs;
  // Le HTML des blocs passe par un repère : micromark le retoucherait sinon.
  const held: string[] = [];
  const hold = (html: string) => `HELD${held.push(html) - 1}DLEH`;
  let steps = 0;
  const render = (source: string): string => {
    const marked = blocks(source, (kind, title, body) => {
      if (kind === "steps") {
        const parts = body.split(/^### /m).slice(1);
        return hold(
          `<ol class="steps" data-steps>${parts
            .map((part) => {
              const at = part.indexOf("\n");
              const name = inline(part.slice(0, at).trim());
              steps++;
              return `<li><details open><summary><span class="number">${steps}</span><strong data-step>${name}</strong></summary><div class="step">${render(part.slice(at))}<label class="js"><input type="checkbox"> ${text.done}</label></div></details></li>`;
            })
            .join("")}</ol>`,
        );
      }
      if (kind === "tabs") {
        const parts = body.split(/^### /m).slice(1);
        // Sans script, chaque onglet est une section titrée : tout reste lisible.
        return hold(
          `<div class="tabs" data-tabs>${parts
            .map((part) => {
              const at = part.indexOf("\n");
              return `<section><p class="tab-title"><strong>${inline(part.slice(0, at).trim())}</strong></p>${render(part.slice(at))}</section>`;
            })
            .join("")}</div>`,
        );
      }
      if (kind === "details")
        return hold(
          `<details class="more"><summary>${inline(title)}</summary><div>${render(body)}</div></details>`,
        );
      if (!CALLOUTS.includes(kind as Callout)) throw new Error(`bloc inconnu : ${kind}`);
      const name = kind as Callout;
      return hold(
        `<aside class="callout ${name}"><p class="title">${icon(name)}<strong>${title ? inline(title) : text.callouts[name]}</strong></p>${render(body)}</aside>`,
      );
    });
    // Le titre d'un bloc de code (```sh title="x") tient dans sa classe.
    const titled = marked.replace(
      /^(\s*`{3,})([\w-]*) title="([^"]+)"$/gm,
      (_, mark: string, name: string, title: string) =>
        `${mark}${name}:${encodeURIComponent(title)}`,
    );
    return micromark(titled, { extensions: [gfm()], htmlExtensions: [gfmHtml()] });
  };
  const inline = (source: string) => render(source).replace(/^<p>|<\/p>$/g, "");

  let html = render(markdown.replaceAll("{{contact}}", CONTACT));
  while (/HELD\d+DLEH/.test(html))
    html = html.replace(/(?:<p>)?HELD(\d+)DLEH(?:<\/p>)?/g, (_, n: string) => held[Number(n)]!);

  const headings: Heading[] = [];
  const used = new Map<string, number>();
  html = html
    .replace(
      /<(?:h([1-4])|strong data-step)>(.*?)<\/(?:h\1|strong)>/gs,
      (_, digit, title: string) => {
        const level = Number(digit ?? 3);
        const base = plain(title)
          .toLowerCase()
          .replace(/[^\p{L}\p{N}]+/gu, "-")
          .replace(/^-|-$/g, "");
        const count = used.get(base) ?? 0;
        used.set(base, count + 1);
        const id = count ? `${base}-${count}` : base;
        headings.push({ id, title: plain(title), level });
        if (!digit) return `<strong id="${id}">${title}</strong>`;
        if (level === 1) return `<h1 id="${id}">${title}</h1>`;
        return `<h${level} id="${id}">${title}<a class="anchor" href="#${id}" aria-label="${text.anchor}">#</a></h${level}>`;
      },
    )
    .replace(/href="([^":]+\.md)(#[^"]*)?"/g, (_, target: string, hash = "") => {
      return `href="${href(lang, posix.join(posix.dirname(file), target))}${hash}"`;
    })
    .replace(
      /<pre><code(?: class="language-([^"]*)")?>([\s\S]*?)<\/code><\/pre>/g,
      (_, info: string | undefined, code: string) => codeBlock(lang, info ?? "", code),
    )
    .replaceAll("<table>", '<div class="scroll" tabindex="0"><table>')
    .replaceAll("</table>", "</table></div>");
  return { html, headings, steps };
}
