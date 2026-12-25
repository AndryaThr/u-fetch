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
import { dirname, join, posix, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { micromark } from "micromark";
import { gfm, gfmHtml } from "micromark-extension-gfm";
import { formatReference } from "./format.mjs";
import { verifyDist } from "./verify.mjs";

export const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
export const DOCS = join(ROOT, "apps", "docs");
export const CONTENT = join(DOCS, "content");
export const DIST = join(DOCS, "dist");
export const LANGS = ["en", "fr", "es"];
const SITE = "https://u-fetch.dev";
/** Page sans fichier Markdown : générée depuis les JSON Schemas. */
const FORMAT = "format-reference";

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
  return `${prefix}${stem.replace(/\/index$/, "")}/index.html`;
}

export function href(lang, file) {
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

function plain(html) {
  return html
    .replace(/<[^>]*>/g, " ")
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&amp;", "&")
    .replace(/\s+/g, " ")
    .trim();
}

/** HTML d'un fichier Markdown : ancres sur les titres, liens `.md` vers la page construite. */
export function markdownToHtml(markdown, lang = "en", file = "index.md") {
  const html = micromark(markdown, { extensions: [gfm()], htmlExtensions: [gfmHtml()] });
  const used = new Map();
  return html
    .replace(/<h([1-4])>(.*?)<\/h\1>/g, (_, level, title) => {
      const base = plain(title)
        .toLowerCase()
        .replace(/[^\p{L}\p{N}]+/gu, "-")
        .replace(/^-|-$/g, "");
      const count = used.get(base) ?? 0;
      used.set(base, count + 1);
      return `<h${level} id="${count ? `${base}-${count}` : base}">${title}</h${level}>`;
    })
    .replace(/href="([^":]+\.md)(#[^"]*)?"/g, (_, target, hash = "") => {
      return `href="${href(lang, posix.join(posix.dirname(file), target))}${hash}"`;
    })
    .replaceAll("<table>", '<div class="table" tabindex="0"><table>')
    .replaceAll("</table>", "</table></div>");
}

const CSS = readFileSync(join(DOCS, "scripts", "site.css"), "utf8")
  .replace(/\/\*.*?\*\//gs, "")
  .replace(/\s+/g, " ");

const TEXT = {
  en: {
    description: "u-fetch, a local, portable API client without an account.",
    footer: "u-fetch: no telemetry. MIT OR Apache-2.0.",
    search: "Search the documentation",
    none: "No result.",
    docs: "Documentation",
    skip: "Skip to content",
    missing: "404: page not found",
    back: "Back to the home page",
  },
  fr: {
    description: "u-fetch, un client d’API local, portable et sans compte.",
    footer: "u-fetch : aucune télémétrie. MIT OR Apache-2.0.",
    search: "Chercher dans la documentation",
    none: "Aucun résultat.",
    docs: "Documentation",
    skip: "Aller au contenu",
  },
  es: {
    description: "u-fetch, un cliente de API local, portátil y sin cuenta.",
    footer: "u-fetch: sin telemetría. MIT OR Apache-2.0.",
    search: "Buscar en la documentación",
    none: "Sin resultados.",
    docs: "Documentación",
    skip: "Ir al contenido",
  },
};

const NAV = {
  en: [
    ["index.md", "Home"],
    ["docs/getting-started.md", "Documentation"],
    ["downloads.md", "Downloads"],
    ["legal.md", "Privacy"],
    ["changelog.md", "Changelog"],
  ],
  fr: [
    ["index.md", "Accueil"],
    ["docs/getting-started.md", "Documentation"],
    ["downloads.md", "Téléchargements"],
    ["legal.md", "Confidentialité"],
    ["changelog.md", "Journal"],
  ],
  es: [
    ["index.md", "Inicio"],
    ["docs/getting-started.md", "Documentación"],
    ["downloads.md", "Descargas"],
    ["legal.md", "Privacidad"],
    ["changelog.md", "Cambios"],
  ],
};

/** Sommaire de la documentation ; `cli/` et `ci/` suivent leurs fichiers. */
const SECTIONS = [
  [
    { en: "Start", fr: "Démarrer", es: "Empezar" },
    ["getting-started", "installation", "requests", "variables", "authentication", "faq"],
  ],
  [
    { en: "Move from another tool", fr: "Venir d’un autre outil", es: "Venir de otra herramienta" },
    ["import-export", "migrate/postman", "migrate/insomnia", "migrate/bruno", "migrate/soapui"],
  ],
  [
    { en: "Test and automate", fr: "Tester et automatiser", es: "Probar y automatizar" },
    ["scripts", "automations", "mock", "load"],
  ],
  [
    { en: "Work", fr: "Travailler", es: "Trabajar" },
    ["protocols", "git", "capture", "plugins", "web", "settings"],
  ],
  [{ en: "File format", fr: "Format de fichiers", es: "Formato de archivos" }, ["format", FORMAT]],
  [{ en: "CI", fr: "CI", es: "CI" }, "ci/"],
  [{ en: "Command line", fr: "Ligne de commande", es: "Línea de comandos" }, "cli/"],
];

/** Sections du sommaire avec leurs fichiers ; une page oubliée arrête le build. */
function sidebar(files) {
  const docs = files.filter((file) => file.startsWith("docs/"));
  const sections = SECTIONS.map(([title, pages]) => [
    title,
    typeof pages === "string"
      ? docs
          .filter((file) => file.startsWith(`docs/${pages}`))
          .sort((a, b) => Number(b.endsWith("/index.md")) - Number(a.endsWith("/index.md")))
      : pages.map((page) => `docs/${page}.md`),
  ]);
  const listed = sections.flatMap(([, pages]) => pages).sort();
  if (JSON.stringify(listed) !== JSON.stringify([...docs].sort()))
    throw new Error(
      `sommaire incomplet : ${docs.filter((file) => !listed.includes(file)).join(", ") || listed.filter((file) => !docs.includes(file)).join(", ")}`,
    );
  return sections;
}

function link(lang, target, label, current) {
  return `<a href="${href(lang, target)}"${current ? ' aria-current="page"' : ""}>${label}</a>`;
}

function page(lang, file, body, menu = "") {
  const text = TEXT[lang];
  const section = (target) =>
    target === file || (target.startsWith("docs/") && file.startsWith("docs/"));
  const nav = NAV[lang]
    .map(([target, label]) => link(lang, target, label, section(target)))
    .join(" ");
  const switcher = LANGS.map(
    (code) =>
      `<a href="${href(code, file)}" lang="${code}" hreflang="${code}"${code === lang ? ' aria-current="true"' : ""}>${code.toUpperCase()}</a>`,
  ).join(" ");
  const alternates = LANGS.map(
    (code) => `<link rel="alternate" hreflang="${code}" href="${SITE}${href(code, file)}">`,
  ).join("");
  const title = plain((body.match(/<h1[^>]*>(.*?)<\/h1>/) || [null, "u-fetch"])[1]);
  const image = lang === "en" ? "/og-image.png" : `/og-image.${lang}.png`;
  const search = `<search><input type="search" data-index="${href(lang, "index.md")}search.json" data-none="${text.none}" aria-label="${text.search}" placeholder="${text.search}" aria-controls="results"><ul id="results" hidden></ul></search>`;
  const main = menu
    ? `<div class="docs"><details class="menu" open><summary>${text.docs}</summary><nav aria-label="${text.docs}">${menu}</nav></details><main id="content">${body}</main></div>`
    : `<main id="content">${body}</main>`;
  return `<!doctype html><html lang="${lang}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${escapeHtml(title)} · u-fetch</title><meta name="description" content="${text.description}"><meta property="og:image" content="${SITE}${image}">${alternates}<link rel="icon" href="/favicon.svg" type="image/svg+xml"><link rel="apple-touch-icon" href="/apple-touch-icon.png"><style>${CSS}</style><script src="/search.js" defer></script></head><body><a class="skip" href="#content">${text.skip}</a><header><strong>u-fetch</strong><nav aria-label="u-fetch">${nav}</nav>${search}<nav aria-label="Languages">${switcher}</nav></header>${main}<footer>${text.footer}</footer></body></html>\n`;
}

function write(path, text) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
}

export function build() {
  rmSync(DIST, { recursive: true, force: true });
  const english = contentFiles("en");
  const files = [...english, `docs/${FORMAT}.md`];
  const sections = sidebar(files);
  for (const lang of LANGS) {
    if (JSON.stringify(contentFiles(lang)) !== JSON.stringify(english)) {
      throw new Error(`content/${lang} n'a pas la même arborescence que content/en`);
    }
    const pages = new Map(
      files.map((file) => {
        const markdown = file.endsWith(`${FORMAT}.md`)
          ? formatReference(lang, ROOT)
          : readFileSync(join(CONTENT, lang, file), "utf8");
        return [file, markdownToHtml(markdown, lang, file)];
      }),
    );
    const title = (file) => (pages.get(file).match(/<h1[^>]*>(.*?)<\/h1>/) ?? [null, file])[1];
    for (const [file, body] of pages) {
      const menu = file.startsWith("docs/")
        ? sections
            .map(
              ([name, targets]) =>
                `<strong>${name[lang]}</strong><ul>${targets
                  .map((target) => `<li>${link(lang, target, title(target), target === file)}</li>`)
                  .join("")}</ul>`,
            )
            .join("")
        : "";
      write(join(DIST, route(lang, file)), page(lang, file, body, menu));
    }
    // Un élément par titre : [page, titre, adresse, texte].
    const index = [...pages].flatMap(([file, body]) =>
      body.split(/(?=<h[1-3] id=)/).flatMap((part) => {
        const heading = /^<h[1-3] id="([^"]*)">(.*?)<\/h/.exec(part);
        if (!heading) return [];
        const text = plain(part.slice(part.indexOf("</h") + 5)).slice(0, 2000);
        const name = plain(title(file));
        return [[name, plain(heading[2]), `${href(lang, file)}#${heading[1]}`, text]];
      }),
    );
    write(join(DIST, href(lang, "index.md"), "search.json"), JSON.stringify(index));
  }
  const missing = TEXT.en;
  write(
    join(DIST, "404.html"),
    page("en", "index.md", `<h1>${missing.missing}</h1><p><a href="/">${missing.back}</a></p>`),
  );
  cpSync(join(DOCS, "scripts", "search.js"), join(DIST, "search.js"));
  for (const icon of ["favicon.svg", "favicon.ico", "apple-touch-icon.png"])
    cpSync(join(ROOT, "assets", "generated", "site", icon), join(DIST, icon));
  write(join(DIST, "robots.txt"), `User-agent: *\nAllow: /\nSitemap: ${SITE}/sitemap.xml\n`);
  const urls = ["/"];
  for (const lang of LANGS) {
    for (const file of files) {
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
