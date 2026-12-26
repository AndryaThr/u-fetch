import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { createI18n } from "@u-fetch/ui/i18n";
import { Icon, type IconName } from "@u-fetch/ui/icons";
import { applyScheme, resolveScheme } from "@u-fetch/ui/theme/apply";
import { renderToStaticMarkup, renderToString } from "react-dom/server";
import { Doc, Plain, type Known } from "./doc";
import { Downloads, type Release } from "./downloads";
import { Feedback } from "./feedback";
import { Home } from "./home";
import { ButtonLink, Page, type Assets } from "./layout";
import { plain, splitMeta, toHtml } from "./markdown";
import { FORMAT, href, sections } from "./pages";
import { LANGS, TEXT, type Lang } from "./text";

export { FORMAT, href, LANGS, toHtml };
export { SHOTS } from "./text";
export { searchIn } from "./islands";

export interface Site {
  /** Dossier `content`. */
  content: string;
  /** Page du format, écrite depuis les JSON Schemas. */
  format(lang: Lang): string;
  releases: Release[];
  /** Taille des captures. */
  size: { width: number; height: number };
  assets: Pick<Assets, "script" | "css" | "font">;
}

/** Fichiers markdown d'une langue, triés. */
export function contentFiles(content: string, lang: Lang): string[] {
  const start = join(content, lang);
  const walk = (dir: string): string[] =>
    readdirSync(dir).flatMap((entry) => {
      const path = join(dir, entry);
      if (statSync(path).isDirectory()) return walk(path);
      return entry.endsWith(".md") ? [relative(start, path).split(sep).join("/")] : [];
    });
  return existsSync(start) ? walk(start).sort() : [];
}

/** Couleurs du schéma « u-fetch », en clair et en sombre. */
function colors(): string {
  const mode = (name: "light" | "dark") => {
    let css = `color-scheme:${name};`;
    const setProperty = (key: string, value: string) => (css += `${key}:${value};`);
    applyScheme(
      { style: { setProperty } } as unknown as HTMLElement,
      resolveScheme(`u-fetch-${name}`),
    );
    return css;
  };
  // Sans script, `data-mode` manque : le système décide.
  return `:root{${mode("light")}}@media(prefers-color-scheme:dark){:root:not([data-mode]){${mode("dark")}}}:root[data-mode=dark]{${mode("dark")}}`;
}

const SPRITE: Record<string, IconName> = {
  copy: "action.duplicate",
  tip: "status.tip",
  info: "status.info",
  warning: "status.warning",
  danger: "status.error",
  prerequisites: "text.tasks",
  success: "status.done",
};
const sprite = () =>
  Object.entries(SPRITE)
    .map(([id, name]) => {
      const svg = /<svg[^>]*>(.*)<\/svg>/s.exec(renderToStaticMarkup(<Icon name={name} />))![1];
      return `<symbol id="i-${id}" viewBox="0 0 24 24">${svg}</symbol>`;
    })
    .join("");

/** Toutes les pages du site : chemin du fichier, puis son contenu. */
export function render(site: Site): Map<string, string> {
  const out = new Map<string, string>();
  const english = contentFiles(site.content, "en");
  const files = [...english, FORMAT].sort();
  const menu = sections(files);
  const assets: Assets = { ...site.assets, colors: colors(), sprite: sprite() };
  // `renderToString` : les parties animées gardent les repères qu'attend `hydrateRoot`.
  const html = (page: React.ReactElement) => `<!doctype html>${renderToString(page)}`;
  const at = (lang: Lang, file: string) => `${href(lang, file).slice(1)}index.html`;

  for (const lang of LANGS) {
    if (contentFiles(site.content, lang).join() !== english.join())
      throw new Error(`content/${lang} n'a pas la même arborescence que content/en`);
    const pages = new Map(
      files.map((file) => {
        const source =
          file === FORMAT
            ? site.format(lang)
            : readFileSync(join(site.content, lang, file), "utf8");
        const { meta, markdown } = splitMeta(source);
        try {
          return [file, { meta, markdown, ...toHtml(markdown, lang, file) }];
        } catch (error) {
          throw new Error(`${lang}/${file} : ${(error as Error).message}`);
        }
      }),
    );
    const known = new Map<string, Known>(
      [...pages].map(([file, { html, meta }]) => [
        file,
        { title: /<h1[^>]*>(.*?)<\/h1>/s.exec(html)?.[1] ?? file, badge: meta.badge },
      ]),
    );
    // La documentation d'abord : à score égal, la recherche garde cet ordre.
    const index: string[][] = [];
    const order = [...pages].sort(
      ([a], [b]) => Number(b.startsWith("docs/")) - Number(a.startsWith("docs/")),
    );
    for (const [file, { html: body, headings, meta, steps, markdown }] of order) {
      const title = plain(known.get(file)!.title);
      const group = menu.find((one) => one.files.includes(file));
      const summary = meta.summary ?? plain(/<p>(.*?)<\/p>/s.exec(body)?.[1] ?? "").slice(0, 200);
      const common = { lang, file, assets, description: summary || undefined };
      if (group) {
        out.set(
          at(lang, file),
          html(
            <Page {...common} title={title} path={[TEXT[lang].site.docs, group.title[lang], title]}>
              <Doc {...{ lang, file, headings, meta, steps, menu, known }} html={body} />
            </Page>,
          ),
        );
        out.set(`${href(lang, file).slice(1, -1)}.md`, markdown);
      } else {
        out.set(
          at(lang, file),
          html(
            <Page {...common} title={title}>
              <Plain html={body} />
            </Page>,
          ),
        );
      }
      // Un élément par titre : [page, titre, adresse, texte].
      for (const part of body.split(/(?=<h[1-3] id=)/)) {
        const heading = /^<h[1-3] id="([^"]*)">(.*?)<\/h/s.exec(part);
        if (!heading) continue;
        const text = plain(part.slice(part.indexOf("</h") + 5)).slice(0, 2000);
        const name = plain(heading[2]!.replace(/<a class="anchor".*/s, ""));
        index.push([title, name, `${href(lang, file)}#${heading[1]}`, text]);
      }
    }
    const home = { lang, file: "index.md", assets };
    out.set(
      at(lang, "index.md"),
      html(
        <Page {...home}>
          <Home lang={lang} size={site.size} />
        </Page>,
      ),
    );
    out.set(
      at(lang, "downloads.md"),
      html(
        <Page
          {...home}
          file="downloads.md"
          title={TEXT[lang].downloads.title}
          description={TEXT[lang].downloads.lead}
        >
          <Downloads lang={lang} releases={site.releases} />
        </Page>,
      ),
    );
    const { t } = createI18n(lang);
    out.set(
      at(lang, "feedback.md"),
      html(
        <Page
          {...home}
          file="feedback.md"
          title={t("feedback-title")}
          description={t("feedback-text")}
        >
          <Feedback lang={lang} />
        </Page>,
      ),
    );
    out.set(`${href(lang, "index.md").slice(1)}search.json`, JSON.stringify(index));
  }
  const text = TEXT.en.site;
  out.set(
    "404.html",
    html(
      <Page lang="en" file="index.md" title={text.missing} assets={assets} lost>
        <main
          id="content"
          className="mx-auto flex min-h-[60vh] max-w-[760px] flex-col items-start justify-center gap-4 px-4 sm:px-6"
        >
          <h1 className="text-[2.2rem] font-semibold tracking-tight">{text.missing}</h1>
          <p className="text-[1.1rem] text-fg-muted">{text.missingText}</p>
          <ButtonLink url="/" primary large>
            {text.back}
          </ButtonLink>
        </main>
      </Page>,
    ),
  );
  return out;
}
