import { Icon } from "@u-fetch/ui/icons";
import type { Heading, Meta } from "./markdown";
import { href, type Section } from "./pages";
import { REPOSITORY, TEXT, type Lang } from "./text";

/** Ce qu'il faut savoir d'une page pour la montrer ailleurs. */
export interface Known {
  /** Titre en HTML : il peut contenir du code. */
  title: string;
  badge?: Meta["badge"];
}

function Badge({
  lang,
  name,
  short = false,
}: {
  lang: Lang;
  name: NonNullable<Meta["badge"]>;
  short?: boolean;
}) {
  const [label, detail, brief] = TEXT[lang].docs.badges[name];
  return (
    <span
      title={detail}
      className="shrink-0 rounded-full border border-border bg-bg px-2 py-px text-[0.75rem] font-medium text-fg-muted"
    >
      {short ? brief : label}
    </span>
  );
}

const Html = ({ html, className }: { html: string; className?: string }) => (
  <span className={className} dangerouslySetInnerHTML={{ __html: html }} />
);

/** Replie le bloc qui précède sur un petit écran, avant le premier affichage. */
const Folded = ({ below }: { below: number }) => (
  <script
    dangerouslySetInnerHTML={{
      __html: `if(innerWidth<${below})document.currentScript.previousElementSibling.open=false`,
    }}
  />
);

function Navigation({
  lang,
  file,
  menu,
  known,
}: {
  lang: Lang;
  file: string;
  menu: Section[];
  known: Map<string, Known>;
}) {
  return (
    <ul className="flex flex-col gap-6">
      {menu.map((group) => {
        // Les longues listes (commandes) se replient ; la page en cours reste visible.
        const long = group.files.length > 8;
        const items = (
          <ul className="mt-1 flex flex-col">
            {group.files.map((target) => {
              const { title, badge } = known.get(target)!;
              return (
                <li key={target}>
                  <a
                    href={href(lang, target)}
                    aria-current={target === file ? "page" : undefined}
                    className="flex items-center gap-2 rounded-md py-1.5 pr-2 pl-8 text-fg-muted hover:bg-bg-hover hover:text-fg aria-[current]:bg-bg-selected aria-[current]:font-semibold aria-[current]:text-fg"
                  >
                    <Html html={title} className="min-w-0 flex-1" />
                    {badge && <Badge lang={lang} name={badge} short />}
                  </a>
                </li>
              );
            })}
          </ul>
        );
        const heading = (
          <>
            <Icon name={group.icon} />
            <span className="flex-1">{group.title[lang]}</span>
          </>
        );
        const style =
          "flex items-center gap-2 px-2 text-[0.78rem] font-semibold tracking-[0.06em] text-fg-muted uppercase";
        return (
          <li key={group.title.en}>
            {long ? (
              <details className="group" open={group.files.includes(file)}>
                <summary
                  className={`${style} cursor-pointer list-none rounded-md py-1 hover:text-fg [&::-webkit-details-marker]:hidden`}
                >
                  {heading}
                  <Icon name="tree.expand" className="size-3.5 group-open:rotate-90" />
                </summary>
                {items}
              </details>
            ) : (
              <>
                <p className={style}>{heading}</p>
                {items}
              </>
            )}
          </li>
        );
      })}
    </ul>
  );
}

function Toc({ lang, headings }: { lang: Lang; headings: Heading[] }) {
  return (
    <details open className="toc group" data-toc>
      <summary className="flex cursor-pointer list-none items-center gap-2 rounded-md py-1 font-semibold [&::-webkit-details-marker]:hidden">
        <span className="flex-1">{TEXT[lang].docs.onPage}</span>
        <Icon name="tree.expand" className="size-3.5 text-fg-muted group-open:rotate-90" />
      </summary>
      <ul className="mt-2 border-l border-border">
        {headings.map(({ id, title, level }) => (
          <li key={id}>
            <a
              href={`#${id}`}
              className={`-ml-px block border-l-2 border-transparent py-1 text-fg-muted hover:text-fg aria-[current]:border-accent aria-[current]:font-medium aria-[current]:text-fg ${level > headings[0]!.level ? "pl-7" : "pl-4"}`}
            >
              {title}
            </a>
          </li>
        ))}
      </ul>
    </details>
  );
}

const CARD =
  "group flex h-full flex-col gap-1 rounded-lg border border-border bg-bg p-4 transition-colors hover:border-accent hover:bg-bg-subtle";

export function Doc({
  lang,
  file,
  html,
  headings,
  meta,
  steps,
  menu,
  known,
}: {
  lang: Lang;
  file: string;
  html: string;
  headings: Heading[];
  meta: Meta;
  steps: number;
  menu: Section[];
  known: Map<string, Known>;
}) {
  const text = TEXT[lang].docs;
  const all = menu.flatMap((group) => group.files);
  const at = all.indexOf(file);
  const previous = all[at - 1];
  const next = all[at + 1];
  const toc = headings.filter(({ level }) => level === 2 || level === 3);
  // Le titre est écrit à part, avec les actions de la page.
  const body = html.replace(/<h1[^>]*>.*?<\/h1>\s*/s, "");
  const source = `${href(lang, file).replace(/\/$/, "")}.md`;
  const edit = file.endsWith("format-reference.md")
    ? "schemas"
    : `apps/docs/content/${lang}/${file}`;
  return (
    <div className="docs mx-auto grid max-w-[1440px] px-4 sm:px-6 lg:grid-cols-[var(--menu,272px)_minmax(0,1fr)] xl:grid-cols-[var(--menu,272px)_minmax(0,1fr)_240px]">
      <div className="docs-menu lg:sticky lg:top-16 lg:h-[calc(100vh-4rem)] lg:overflow-y-auto lg:border-r lg:border-border lg:py-6 lg:pr-4">
        <button
          type="button"
          data-collapse
          hidden
          aria-expanded="true"
          aria-label={text.collapse}
          title={text.collapse}
          data-expand={text.expand}
          className="mb-3 ml-auto flex size-8 cursor-pointer items-center justify-center rounded-md text-fg-muted hover:bg-bg-hover hover:text-fg max-lg:hidden"
        >
          <Icon name="rail.collapse" />
        </button>
        <details open className="menu group/menu max-lg:border-b max-lg:border-border max-lg:py-3">
          <summary className="flex cursor-pointer list-none items-center gap-2 rounded-md py-1 font-semibold lg:hidden [&::-webkit-details-marker]:hidden">
            <Icon name="app.menu" />
            {TEXT[lang].site.docs}
          </summary>
          <nav aria-label={TEXT[lang].site.docs} className="max-lg:pt-4">
            <Navigation lang={lang} file={file} menu={menu} known={known} />
          </nav>
        </details>
        <Folded below={1024} />
      </div>
      {toc.length > 1 && (
        <nav
          aria-label={text.onPage}
          className="max-xl:border-b max-xl:border-border max-xl:py-3 lg:max-xl:col-start-2 lg:max-xl:mx-10 xl:sticky xl:top-16 xl:col-start-3 xl:row-start-1 xl:h-[calc(100vh-4rem)] xl:overflow-y-auto xl:py-10 xl:text-[0.92rem]"
        >
          <Toc lang={lang} headings={toc} />
          <Folded below={1280} />
          <p className="mt-5 max-xl:hidden">
            <a
              href={`${REPOSITORY}/edit/main/${edit}`}
              className="inline-flex items-center gap-2 rounded-sm text-fg-muted hover:text-fg hover:underline"
            >
              <Icon name="action.edit" />
              {text.edit}
            </a>
          </p>
        </nav>
      )}
      <main
        id="content"
        className="min-w-0 py-8 lg:col-start-2 lg:px-10 lg:py-10 xl:row-start-1 xl:px-14"
        data-file={file}
      >
        <article className="mx-auto max-w-[760px]">
          <div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-3">
            <h1
              className="text-[clamp(1.9rem,1.4rem+1.6vw,2.6rem)] leading-tight font-semibold tracking-tight"
              dangerouslySetInnerHTML={{ __html: known.get(file)!.title }}
            />
            <div className="js flex items-center gap-2 pt-1.5">
              {meta.badge && <Badge lang={lang} name={meta.badge} />}
              <span className="relative inline-flex rounded-md border border-input">
                <button
                  type="button"
                  data-copy-page={source}
                  className="inline-flex h-control cursor-pointer items-center gap-2 rounded-l-md px-3 hover:bg-bg-hover"
                >
                  <Icon name="action.duplicate" />
                  <span data-label>{text.copy}</span>
                </button>
                <details className="popup">
                  <summary
                    aria-label={text.copyMore}
                    title={text.copyMore}
                    className="flex h-control w-8 cursor-pointer list-none items-center justify-center rounded-r-md border-l border-input hover:bg-bg-hover [&::-webkit-details-marker]:hidden"
                  >
                    <Icon name="tree.collapse" className="size-3.5" />
                  </summary>
                  <a
                    href={source}
                    className="absolute top-full right-0 z-10 mt-1 rounded-md border border-border bg-bg-raised px-3 py-2 whitespace-nowrap shadow-raised hover:bg-bg-hover"
                  >
                    {text.open}
                  </a>
                </details>
              </span>
            </div>
          </div>
          {meta.summary && (
            <aside className="mt-6 rounded-lg border border-border bg-bg-subtle px-5 py-4">
              <p className="font-semibold">{text.brief}</p>
              <p className="mt-1 leading-relaxed">{meta.summary}</p>
            </aside>
          )}
          <div className="prose mt-8" dangerouslySetInnerHTML={{ __html: body }} />
          {meta.next.length > 0 && (
            <section className="mt-14">
              <h2 className="text-[1.5rem] font-semibold tracking-tight">{text.next}</h2>
              <ol className="mt-5 grid gap-4 sm:grid-cols-2">
                {meta.next.map((page, i) => {
                  const target = known.get(`docs/${page}`);
                  if (!target) throw new Error(`${file} : page inconnue dans « next » : ${page}`);
                  return (
                    <li key={page}>
                      <a href={href(lang, `docs/${page}`)} className={CARD}>
                        <span className="font-semibold text-accent">{i + 1}</span>
                        <Html html={target.title} className="font-semibold" />
                      </a>
                    </li>
                  );
                })}
              </ol>
            </section>
          )}
          <nav
            aria-label={`${text.previousPage} / ${text.nextPage}`}
            className="mt-14 grid gap-4 border-t border-border pt-8 sm:grid-cols-2"
          >
            {previous && (
              <a href={href(lang, previous)} rel="prev" className={CARD}>
                <span className="text-fg-muted">{text.previousPage}</span>
                <Html html={known.get(previous)!.title} className="font-semibold" />
              </a>
            )}
            {next && (
              <a href={href(lang, next)} rel="next" className={`${CARD} text-right sm:col-start-2`}>
                <span className="text-fg-muted">{text.nextPage}</span>
                <Html html={known.get(next)!.title} className="font-semibold" />
              </a>
            )}
          </nav>
        </article>
      </main>
      {steps > 0 && (
        <aside
          data-progress={file}
          aria-label={text.progress}
          hidden
          className="fixed right-5 bottom-5 z-20 flex w-60 flex-col gap-2 rounded-lg border border-border bg-bg-raised p-4 shadow-raised"
        >
          <p className="flex justify-between font-semibold">
            {text.progress}
            <span data-count role="status" className="tabular-nums" />
          </p>
          <progress max={steps} value={0} aria-label={text.progress} className="w-full" />
          <button
            type="button"
            data-reset
            className="cursor-pointer self-start rounded-sm text-fg-muted hover:text-fg hover:underline"
          >
            {text.reset}
          </button>
        </aside>
      )}
      <a
        href="#content"
        data-top
        hidden
        aria-label={text.top}
        title={text.top}
        className="fixed bottom-5 left-5 z-20 flex size-10 items-center justify-center rounded-full border border-border bg-bg-raised shadow-raised hover:bg-bg-hover"
      >
        <Icon name="action.up" />
      </a>
    </div>
  );
}

/** Page de texte hors documentation : légal, journal des versions. */
export function Plain({ html }: { html: string }) {
  return (
    <main id="content" className="mx-auto max-w-[760px] px-4 py-14 sm:px-6">
      <article className="prose" dangerouslySetInnerHTML={{ __html: html }} />
    </main>
  );
}
