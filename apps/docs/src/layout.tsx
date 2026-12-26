import { Icon, type IconName } from "@u-fetch/ui/icons";
import { SITE } from "@u-fetch/ui/site";
import type { ReactNode } from "react";
import { Island } from "./islands";
import { href } from "./pages";
import { LANG_NAMES, LANGS, REPOSITORY, TEXT, type Lang } from "./text";

/** Fichiers de la page, hachés par Vite. */
export interface Assets {
  script: string;
  css: string[];
  /** Police du texte, demandée dès l'en-tête. */
  font: string;
  /** Couleurs des deux modes. */
  colors: string;
  /** Icônes que le contenu en markdown reprend par `<use>`. */
  sprite: string;
}

export const LINK =
  "rounded-sm text-accent underline decoration-from-font underline-offset-3 hover:decoration-2";
const BUTTON =
  "inline-flex shrink-0 items-center justify-center gap-2 rounded-md border whitespace-nowrap transition-colors";
export const PRIMARY = `${BUTTON} border-transparent bg-primary font-semibold text-primary-foreground hover:brightness-110`;
export const OUTLINE = `${BUTTON} border-input bg-bg hover:bg-bg-hover`;

export function ButtonLink({
  url,
  primary = false,
  large = false,
  icon,
  className = "",
  children,
}: {
  url: string;
  primary?: boolean;
  large?: boolean;
  icon?: IconName;
  className?: string;
  children: ReactNode;
}) {
  return (
    <a
      href={url}
      className={`${primary ? PRIMARY : OUTLINE} ${large ? "h-11 px-5 text-[1.05em]" : "h-control px-3"} ${className}`}
    >
      {icon && <Icon name={icon} />}
      {children}
    </a>
  );
}

// Avant l'affichage : le thème choisi, ou celui du système. Le script est le seul de la
// page à être écrit dans le HTML ; il suit aussi un changement fait dans un autre onglet.
const THEME = `(()=>{const r=document.documentElement,m=matchMedia("(prefers-color-scheme: dark)"),f=()=>{let t=null;try{t=localStorage.getItem("u-fetch-theme")}catch{}r.dataset.mode=t==="light"||t==="dark"?t:m.matches?"dark":"light"};f();m.addEventListener("change",f);addEventListener("storage",f);addEventListener("u-fetch-theme",f)})()`;

function Header({ lang, file, path }: { lang: Lang; file: string; path?: string[] }) {
  const text = TEXT[lang].site;
  const links: [string, string][] = [
    [href(lang, "docs/getting-started.md"), text.docs],
    [href(lang, "downloads.md"), text.downloads],
    [href(lang, "docs/faq.md"), text.faq],
  ];
  const here = href(lang, file);
  const current = (url: string) =>
    url === here || (url === links[0]![0] && path !== undefined && here !== links[2]![0]);
  const pages = Object.fromEntries(LANGS.map((code) => [code, href(code, file)])) as Record<
    Lang,
    string
  >;
  return (
    <header className="sticky top-0 z-30 border-b border-border bg-bg">
      <div className="mx-auto flex h-16 max-w-[1440px] items-center gap-1.5 px-4 sm:gap-2 sm:px-6">
        <a
          href={href(lang, "index.md")}
          className="mr-2 inline-flex shrink-0 items-center gap-2.5 rounded-md whitespace-nowrap text-[1.15em] font-semibold tracking-tight"
        >
          <img src="/favicon.svg" alt="" width="28" height="28" />
          u-fetch
        </a>
        {path && (
          <nav
            aria-label={TEXT[lang].docs.path}
            className="min-w-0 flex-1 overflow-clip max-[1400px]:hidden"
          >
            <ol className="flex items-center gap-1.5 text-fg-muted">
              {path.map((part, i) => (
                <li
                  key={part}
                  className={`flex items-center gap-1.5 ${i === path.length - 1 ? "min-w-0" : "shrink-0"}`}
                >
                  <span aria-hidden="true">/</span>
                  <span
                    className={i === path.length - 1 ? "truncate text-fg" : "whitespace-nowrap"}
                    aria-current={i === path.length - 1 ? "page" : undefined}
                  >
                    {part}
                  </span>
                </li>
              ))}
            </ol>
          </nav>
        )}
        <nav aria-label={text.nav} className="ml-auto flex gap-0.5 max-lg:hidden">
          {links.map(([url, label]) => (
            <a
              key={url}
              href={url}
              aria-current={current(url) ? "page" : undefined}
              className="rounded-md px-3 py-1.5 text-fg-muted hover:bg-bg-hover hover:text-fg aria-[current]:text-fg aria-[current]:font-semibold"
            >
              {label}
            </a>
          ))}
        </nav>
        <span className="js flex items-center gap-0.5 max-lg:ml-auto">
          <Island name="Search" lang={lang} />
          <Island name="LanguageMenu" lang={lang} pages={pages} />
          <Island name="ThemeMenu" lang={lang} />
        </span>
        <ButtonLink url="/app/" primary className="max-sm:hidden">
          {text.app}
        </ButtonLink>
        <span className="js contents">
          <Island
            name="MobileMenu"
            lang={lang}
            links={[[href(lang, "index.md"), text.home], ...links, ["/app/", text.app]]}
          />
        </span>
      </div>
    </header>
  );
}

function Footer({ lang, file }: { lang: Lang; file: string }) {
  const text = TEXT[lang].site;
  const columns: [string, [string, string][]][] = [
    [
      text.use,
      [
        ["/app/", text.app],
        [href(lang, "downloads.md"), text.downloads],
        [href(lang, "docs/getting-started.md"), text.docs],
        [href(lang, "docs/faq.md"), text.faq],
      ],
    ],
    [
      text.project,
      [
        [REPOSITORY, text.source],
        [href(lang, "changelog.md"), text.changelog],
        [href(lang, "feedback.md"), text.feedback],
      ],
    ],
    [
      text.legal,
      [
        [href(lang, "legal/terms.md"), text.terms],
        [href(lang, "legal/privacy.md"), text.privacy],
        [href(lang, "legal/licenses.md"), text.licenses],
      ],
    ],
  ];
  return (
    <footer className="border-t border-border bg-bg-subtle">
      <div className="mx-auto grid max-w-[1440px] gap-10 px-4 py-12 sm:px-6 md:grid-cols-[2fr_1fr_1fr_1fr_1fr]">
        <div className="flex max-w-xs flex-col gap-3">
          <img src="/favicon.svg" alt="" width="28" height="28" loading="lazy" />
          <p className="text-fg-muted">{text.footer}</p>
        </div>
        {columns.map(([title, links]) => (
          <nav key={title} aria-label={title}>
            <h2 className="mb-3 font-semibold">{title}</h2>
            <ul className="flex flex-col gap-2">
              {links.map(([url, label]) => (
                <li key={url}>
                  <a href={url} className="rounded-sm text-fg-muted hover:text-fg hover:underline">
                    {label}
                  </a>
                </li>
              ))}
            </ul>
          </nav>
        ))}
        <nav aria-label={text.language}>
          <h2 className="mb-3 font-semibold">{text.language}</h2>
          <ul className="flex flex-col gap-2">
            {LANGS.map((code) => (
              <li key={code}>
                <a
                  href={href(code, file)}
                  lang={code}
                  hrefLang={code}
                  aria-current={code === lang || undefined}
                  className="rounded-sm text-fg-muted hover:text-fg hover:underline aria-[current]:font-semibold aria-[current]:text-fg"
                >
                  {LANG_NAMES[code]}
                </a>
              </li>
            ))}
          </ul>
        </nav>
      </div>
    </footer>
  );
}

/** Page entière. `path` : son emplacement dans la documentation. */
export function Page({
  lang,
  file,
  title,
  description = TEXT[lang].site.description,
  path,
  assets,
  lost = false,
  children,
}: {
  lang: Lang;
  file: string;
  title?: string;
  description?: string;
  path?: string[];
  assets: Assets;
  /** Page d'erreur : ni adresse canonique, ni indexation. */
  lost?: boolean;
  children: ReactNode;
}) {
  const text = TEXT[lang].site;
  const full = title ? `${title} · u-fetch` : `u-fetch · ${TEXT[lang].home.title}`;
  const image = `${SITE}/${lang === "en" ? "og-image.png" : `og-image.${lang}.png`}`;
  return (
    <html lang={lang}>
      <head>
        <meta charSet="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <script dangerouslySetInnerHTML={{ __html: THEME }} />
        <title>{full}</title>
        <meta name="description" content={description} />
        {lost ? (
          <meta name="robots" content="noindex" />
        ) : (
          <>
            <link rel="canonical" href={`${SITE}${href(lang, file)}`} />
            {LANGS.map((code) => (
              <link
                key={code}
                rel="alternate"
                hrefLang={code}
                href={`${SITE}${href(code, file)}`}
              />
            ))}
            <link rel="alternate" hrefLang="x-default" href={`${SITE}${href("en", file)}`} />
          </>
        )}
        <meta property="og:title" content={full} />
        <meta property="og:description" content={description} />
        <meta property="og:type" content="website" />
        <meta property="og:image" content={image} />
        <meta name="twitter:card" content="summary_large_image" />
        <link rel="icon" href="/favicon.svg" type="image/svg+xml" />
        <link rel="apple-touch-icon" href="/apple-touch-icon.png" />
        {file === "index.md" &&
          // Grande capture de la première vue, dans le thème probable.
          (["light", "dark"] as const).map((mode) => (
            <link
              key={mode}
              rel="preload"
              as="image"
              type="image/webp"
              media={`(prefers-color-scheme: ${mode})`}
              fetchPriority="high"
              href={`/media/${lang}/request-${mode}.webp`}
            />
          ))}
        <link rel="preload" as="font" type="font/woff2" crossOrigin="" href={assets.font} />
        <style dangerouslySetInnerHTML={{ __html: assets.colors }} />
        {assets.css.map((url) => (
          <link key={url} rel="stylesheet" href={url} />
        ))}
        <noscript>
          <style>{".js{display:none!important}"}</style>
        </noscript>
        <script type="module" src={assets.script} />
      </head>
      <body className="flex min-h-screen flex-col">
        <a
          href="#content"
          className="sr-only z-50 rounded-md bg-primary px-4 py-2 text-primary-foreground focus:not-sr-only focus:fixed focus:top-3 focus:left-3"
        >
          {text.skip}
        </a>
        <svg
          width="0"
          height="0"
          className="absolute"
          aria-hidden="true"
          dangerouslySetInnerHTML={{ __html: assets.sprite }}
        />
        <Header lang={lang} file={file} path={path} />
        {children}
        <div className="mt-auto">
          <Footer lang={lang} file={file} />
        </div>
      </body>
    </html>
  );
}

/** Image en deux versions : celle du thème affiché est la seule chargée. */
export function Shot({
  lang,
  name,
  size,
  first = false,
  className = "",
}: {
  lang: Lang;
  name: string;
  size: { width: number; height: number };
  first?: boolean;
  className?: string;
}) {
  const alt = TEXT[lang].home.shots[name as "request"].alt;
  const file = `${lang}/${name}`;
  return (
    <div
      className={`relative overflow-clip rounded-lg border border-border bg-bg-subtle shadow-raised ${className}`}
    >
      {(["light", "dark"] as const).map((mode) => (
        <img
          key={mode}
          src={`/media/${file}-${mode}.webp`}
          alt={alt}
          {...size}
          loading="lazy"
          decoding="async"
          fetchPriority={first ? "high" : undefined}
          className={`only-${mode} h-auto w-full`}
        />
      ))}
      <Island name="Zoom" lang={lang} shot={file} alt={alt} />
    </div>
  );
}
