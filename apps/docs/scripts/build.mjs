import {
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { verifyDist } from "./verify.mjs";

export const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
export const DOCS = join(ROOT, "apps", "docs");
export const CONTENT = join(DOCS, "content");
export const DIST = join(DOCS, "dist");
export const LANGS = ["en", "fr", "es"];
const SITE = "https://u-fetch.dev";

export function contentFiles(lang) {
  const start = join(CONTENT, lang);
  const out = [];
  const walk = (dir) => {
    for (const entry of readdirSync(dir)) {
      const path = join(dir, entry);
      if (statSync(path).isDirectory()) walk(path);
      else if (entry.endsWith(".md")) out.push(relative(start, path).split(sep).join("/"));
    }
  };
  if (existsSync(start)) walk(start);
  return out.sort();
}

function route(lang, file) {
  const stem = file.replace(/\.md$/, "");
  const prefix = lang === "en" ? "" : lang + "/";
  if (stem === "index") return prefix + "index.html";
  return `${prefix}${stem}/index.html`;
}

function href(lang, file) {
  const target = route(lang, file).replace(/index\.html$/, "");
  return "/" + target;
}

function escapeHtml(text) {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function inline(text) {
  let out = escapeHtml(text);
  out = out.replace(/`([^`]+)`/g, "<code>$1</code>");
  out = out.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  out = out.replace(/\[([^\]]+)\]\(([^)]+)\)/g, '<a href="$2">$1</a>');
  return out;
}

export function markdownToHtml(markdown) {
  const lines = markdown.replace(/\r\n?/g, "\n").split("\n");
  const html = [];
  let paragraph = [];
  let list = [];
  let inCode = false;
  let code = [];
  const flushParagraph = () => {
    if (paragraph.length) html.push(`<p>${inline(paragraph.join(" "))}</p>`);
    paragraph = [];
  };
  const flushList = () => {
    if (list.length)
      html.push(`<ul>${list.map((item) => `<li>${inline(item)}</li>`).join("")}</ul>`);
    list = [];
  };
  for (const line of lines) {
    if (line.startsWith("```")) {
      flushParagraph();
      flushList();
      if (inCode) {
        html.push(`<pre><code>${escapeHtml(code.join("\n"))}</code></pre>`);
        code = [];
      }
      inCode = !inCode;
      continue;
    }
    if (inCode) {
      code.push(line);
      continue;
    }
    const heading = /^(#{1,3})\s+(.*)$/.exec(line);
    if (heading) {
      flushParagraph();
      flushList();
      const level = heading[1].length;
      html.push(`<h${level}>${inline(heading[2])}</h${level}>`);
      continue;
    }
    if (line.startsWith("- ")) {
      flushParagraph();
      list.push(line.slice(2));
      continue;
    }
    if (line.trim() === "") {
      flushParagraph();
      flushList();
      continue;
    }
    paragraph.push(line.trim());
  }
  flushParagraph();
  flushList();
  if (inCode) html.push(`<pre><code>${escapeHtml(code.join("\n"))}</code></pre>`);
  return html.join("\n");
}

const CSS = `:root{color-scheme:light dark;font-family:Inter,system-ui,sans-serif;line-height:1.55}body{margin:0}header,main,footer{max-width:62rem;margin:auto;padding:1rem}header{border-bottom:1px solid #8884;display:flex;flex-wrap:wrap;gap:1rem;align-items:center}nav{display:flex;gap:.8rem;flex-wrap:wrap}a{color:#2563eb}pre{overflow:auto;padding:1rem;border:1px solid #8884;border-radius:6px}code{font-family:'JetBrains Mono',monospace}footer{border-top:1px solid #8884;font-size:.9rem}@media (prefers-color-scheme:dark){a{color:#93c5fd}}`;

const NAV = {
  en: [
    ["index.md", "Home"],
    ["docs/getting-started.md", "Get started"],
    ["docs/installation.md", "Installation"],
    ["downloads.md", "Downloads"],
    ["legal.md", "Privacy"],
    ["changelog.md", "Changelog"],
  ],
  fr: [
    ["index.md", "Accueil"],
    ["docs/getting-started.md", "Démarrer"],
    ["docs/installation.md", "Installation"],
    ["downloads.md", "Téléchargements"],
    ["legal.md", "Confidentialité"],
    ["changelog.md", "Journal"],
  ],
  es: [
    ["index.md", "Inicio"],
    ["docs/getting-started.md", "Empezar"],
    ["docs/installation.md", "Instalación"],
    ["downloads.md", "Descargas"],
    ["legal.md", "Privacidad"],
    ["changelog.md", "Cambios"],
  ],
};

function page(lang, file, body) {
  const nav = NAV[lang]
    .map(
      ([target, label]) =>
        `<a href="${href(lang, target)}"${target === file ? ' aria-current="page"' : ""}>${label}</a>`,
    )
    .join(" ");
  const switcher = LANGS.map(
    (code) =>
      `<a href="${href(code, file)}"${code === lang ? ' aria-current="true"' : ""}>${code.toUpperCase()}</a>`,
  ).join(" ");
  const title = (body.match(/<h1>([^<]+)<\/h1>/) || [null, "u-fetch"])[1];
  return `<!doctype html><html lang="${lang}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${title} · u-fetch</title><meta name="description" content="u-fetch, un client HTTP local, portable et sans compte."><meta property="og:image" content="/og-image.png"><style>${CSS}</style></head><body><header><strong>u-fetch</strong><nav aria-label="Navigation">${nav}</nav><nav aria-label="Languages">${switcher}</nav></header><main>${body}</main><footer>u-fetch — aucune télémétrie. MIT OR Apache-2.0.</footer></body></html>\n`;
}

function write(path, text) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
}

export function build() {
  rmSync(DIST, { recursive: true, force: true });
  const english = contentFiles("en");
  for (const lang of LANGS) {
    const files = contentFiles(lang);
    if (JSON.stringify(files) !== JSON.stringify(english)) {
      throw new Error(`content/${lang} n'a pas la même arborescence que content/en`);
    }
    for (const file of files) {
      const markdown = readFileSync(join(CONTENT, lang, file), "utf8");
      write(join(DIST, route(lang, file)), page(lang, file, markdownToHtml(markdown)));
    }
  }
  write(
    join(DIST, "404.html"),
    page(
      "en",
      "index.md",
      '<h1>404 — page introuvable</h1><p><a href="/">Retour à l\'accueil</a></p>',
    ),
  );
  write(join(DIST, "robots.txt"), `User-agent: *\nAllow: /\nSitemap: ${SITE}/sitemap.xml\n`);
  const urls = ["/"];
  for (const lang of LANGS) {
    for (const file of english) {
      const target = "/" + route(lang, file).replace(/index\.html$/, "");
      if (target !== "/") urls.push(target);
    }
  }
  write(
    join(DIST, "sitemap.xml"),
    `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${urls.map((url) => `<url><loc>${SITE}${url}</loc></url>`).join("")}</urlset>\n`,
  );
  cpSync(join(ROOT, "schemas"), join(DIST, "schemas"), { recursive: true });
  cpSync(join(ROOT, "assets", "generated", "site", "og-image.en.png"), join(DIST, "og-image.png"));
  for (const lang of ["fr", "es"]) {
    cpSync(
      join(ROOT, "assets", "generated", "site", `og-image.${lang}.png`),
      join(DIST, `og-image.${lang}.png`),
    );
  }
  const report = verifyDist(DIST, ROOT);
  console.log(
    `docs: ${report.files} fichiers, ${report.links} liens internes vérifiés → ${relative(ROOT, DIST)}`,
  );
  return report;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) build();
