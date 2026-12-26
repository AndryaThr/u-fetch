import { Button } from "@u-fetch/ui/ui/button";
import { Dialog } from "@u-fetch/ui/ui/dialog";
import { Input } from "@u-fetch/ui/ui/field";
import { Menu, MenuChoice, MenuItem } from "@u-fetch/ui/ui/menu";
import { Icon, type IconName } from "@u-fetch/ui/icons";
import { type ComponentType, useEffect, useState, useSyncExternalStore } from "react";
import { LANG_NAMES, LANGS, TEXT, type Lang } from "./text";

/** Choix de thème, gardé d'une visite à l'autre ; absent : celui du système. */
const THEME = "u-fetch-theme";
type Theme = "system" | "light" | "dark";
const THEMES: Record<Theme, IconName> = {
  system: "app.theme-system",
  light: "app.theme-light",
  dark: "app.theme-dark",
};

function ThemeMenu({ lang }: { lang: Lang }) {
  const text = TEXT[lang].site;
  const theme = useSyncExternalStore(
    (changed) => {
      window.addEventListener("u-fetch-theme", changed);
      return () => window.removeEventListener("u-fetch-theme", changed);
    },
    () => (localStorage.getItem(THEME) as Theme | null) ?? "system",
    () => "system" as const,
  );
  const choose = (next: Theme) => {
    if (next === "system") localStorage.removeItem(THEME);
    else localStorage.setItem(THEME, next);
    window.dispatchEvent(new Event("u-fetch-theme"));
  };
  return (
    <Menu
      trigger={
        <Button variant="ghost" size="icon" aria-label={text.theme} title={text.theme}>
          <Icon name={THEMES[theme]} />
        </Button>
      }
    >
      <MenuChoice
        label={text.theme}
        value={theme}
        options={(Object.keys(THEMES) as Theme[]).map((name) => [name, text.themes[name]] as const)}
        onChange={choose}
      />
    </Menu>
  );
}

function LanguageMenu({ lang, pages }: { lang: Lang; pages: Record<Lang, string> }) {
  const text = TEXT[lang].site;
  return (
    <Menu
      trigger={
        <Button variant="ghost" className="px-2" title={text.language}>
          <Icon name="app.language" />
          <span className="sr-only">{text.language}</span>
          <span className="max-sm:sr-only">{LANG_NAMES[lang]}</span>
          <Icon name="tree.collapse" className="size-3.5" />
        </Button>
      }
    >
      {LANGS.map((code) => (
        <MenuItem key={code} asChild>
          <a
            href={pages[code]}
            lang={code}
            hrefLang={code}
            aria-current={code === lang || undefined}
          >
            <span className="flex-1">{LANG_NAMES[code]}</span>
            {code === lang && <Icon name="status.done" className="text-accent" />}
          </a>
        </MenuItem>
      ))}
    </Menu>
  );
}

type Entry = [page: string, title: string, url: string, text: string];
const fold = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** Entrées qui contiennent tous les mots ; un mot du titre compte dix fois plus. */
export function searchIn(index: readonly Entry[], query: string): Entry[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  return index
    .map((entry) => {
      const heading = fold(`${entry[0]} ${entry[1]}`);
      const content = fold(entry[3]);
      const scores = words.map((word) =>
        heading.includes(word) ? 10 : content.includes(word) ? 1 : 0,
      );
      return { entry, score: scores.includes(0) ? 0 : scores.reduce<number>((a, b) => a + b, 0) };
    })
    .filter(({ score }) => score > 0)
    .sort((a, b) => b.score - a.score)
    .slice(0, 12)
    .map(({ entry }) => entry);
}

function SearchDialog({ lang, onClose }: { lang: Lang; onClose(): void }) {
  const text = TEXT[lang].site;
  const [index, setIndex] = useState<Entry[]>([]);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  useEffect(() => {
    void fetch(`${lang === "en" ? "/" : `/${lang}/`}search.json`)
      .then((response) => response.json())
      .then(setIndex);
  }, [lang]);
  const found = searchIn(index, query);
  return (
    <Dialog title={text.searchLong} hideTitle onClose={onClose} className="top-[10vh] gap-2">
      <Input
        type="search"
        autoFocus
        role="combobox"
        aria-expanded={found.length > 0}
        aria-controls="search-results"
        aria-activedescendant={found[active] ? `search-${active}` : undefined}
        aria-label={text.searchLong}
        placeholder={text.searchLong}
        className="h-10 text-[1.05em]"
        value={query}
        onChange={(event) => {
          setQuery(event.target.value);
          setActive(0);
        }}
        onKeyDown={(event) => {
          const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
          if (step) {
            event.preventDefault();
            setActive((at) => Math.max(0, Math.min(found.length - 1, at + step)));
          } else if (event.key === "Enter" && found[active]) location.href = found[active][2];
        }}
      />
      <ul id="search-results" role="listbox" aria-label={text.search} className="overflow-auto">
        {found.map(([page, title, url, content], i) => (
          <li
            key={url}
            id={`search-${i}`}
            role="option"
            aria-selected={i === active}
            ref={(item) => {
              if (i === active) item?.scrollIntoView({ block: "nearest" });
            }}
            className="rounded-md aria-selected:bg-bg-selected"
          >
            <a
              href={url}
              tabIndex={-1}
              onClick={onClose}
              onMouseMove={() => setActive(i)}
              className="block px-3 py-2"
            >
              <span className="block font-semibold">{title}</span>
              <span className="block truncate text-fg-muted">
                {page === title ? content.slice(0, 120) : page}
              </span>
            </a>
          </li>
        ))}
      </ul>
      <p role="status" className="px-3 pb-1 text-fg-muted">
        {query.trim() === "" ? text.searchHint : found.length === 0 && text.none}
      </p>
    </Dialog>
  );
}

function Search({ lang }: { lang: Lang }) {
  const text = TEXT[lang].site;
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "k") return;
      event.preventDefault();
      setOpen(true);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  return (
    <>
      <Button
        title={text.searchLong}
        className="text-fg-muted max-md:border-transparent max-md:bg-transparent max-md:px-2"
        onClick={() => setOpen(true)}
      >
        <Icon name="action.search" />
        <span className="max-md:sr-only">{text.search}</span>
        <kbd aria-hidden="true" className="ml-3 max-md:hidden">
          Ctrl K
        </kbd>
      </Button>
      {open && <SearchDialog lang={lang} onClose={() => setOpen(false)} />}
    </>
  );
}

/** Navigation d'un petit écran. */
function MobileMenu({ lang, links }: { lang: Lang; links: [string, string][] }) {
  const text = TEXT[lang].site;
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button
        variant="ghost"
        size="icon"
        className="lg:hidden"
        aria-label={text.menu}
        aria-expanded={open}
        onClick={() => setOpen(true)}
      >
        <Icon name="app.menu" />
      </Button>
      {open && (
        <Dialog title={text.menu} onClose={() => setOpen(false)} className="top-4 max-h-[90vh]">
          <nav aria-label={text.nav} className="flex flex-col">
            {links.map(([url, label]) => (
              <a key={url} href={url} className="rounded-md px-2 py-2.5 hover:bg-bg-hover">
                {label}
              </a>
            ))}
          </nav>
          <Button onClick={() => setOpen(false)}>{text.close}</Button>
        </Dialog>
      )}
    </>
  );
}

/** Capture qui s'ouvre en grand ; sans script, un lien vers l'image. */
function Zoom({ lang, shot, alt }: { lang: Lang; shot: string; alt: string }) {
  const [open, setOpen] = useState(false);
  const mode = typeof document === "undefined" ? "light" : document.documentElement.dataset.mode;
  return (
    <>
      <a
        href={`/media/${shot}-light.webp`}
        aria-label={`${TEXT[lang].home.enlarge} (${alt})`}
        className="absolute inset-0 cursor-zoom-in rounded-[inherit]"
        onClick={(event) => {
          if (event.ctrlKey || event.metaKey) return;
          event.preventDefault();
          setOpen(true);
        }}
      />
      {open && (
        <Dialog
          title={alt}
          onClose={() => setOpen(false)}
          className="top-[4vh] max-h-[92vh] w-[min(1500px,96vw)]"
        >
          <img
            src={`/media/${shot}-${mode}.webp`}
            alt=""
            className="min-h-0 rounded-md border border-border object-contain"
          />
          <Button className="self-end" onClick={() => setOpen(false)}>
            {TEXT[lang].site.close}
          </Button>
        </Dialog>
      )}
    </>
  );
}

/** Parties animées par React ; le reste de la page est du HTML sans script. */
export const ISLANDS = { LanguageMenu, MobileMenu, Search, ThemeMenu, Zoom };
export type IslandName = keyof typeof ISLANDS;

/** Écrit une partie animée dans la page, avec de quoi la réveiller (`client.tsx`). */
export function Island<Name extends IslandName>({
  name,
  ...props
}: { name: Name } & Parameters<(typeof ISLANDS)[Name]>[0]) {
  const Part = ISLANDS[name] as unknown as ComponentType<typeof props>;
  return (
    <div className="contents" data-island={name} data-props={JSON.stringify(props)}>
      <Part {...props} />
    </div>
  );
}
