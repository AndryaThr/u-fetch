import { createContext, memo, useContext, useDeferredValue, useMemo, type ReactNode } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { useApp } from "../context";

const plugins = [remarkGfm];
/** Lien vers un élément de la collection, par son `id` (plan 79). */
const ITEM = "#item:";

interface Links {
  /** Remplace l'ouverture directe d'un lien dans le navigateur. */
  onLink?(url: string): void;
  /** Élément cité : son nom actuel et de quoi l'ouvrir. */
  item?(id: string): { name: string; open(): void } | undefined;
}
const LinksContext = createContext<Links>({});

function Link({ url, children }: { url?: string; children?: ReactNode }) {
  const { transport } = useApp();
  const { onLink } = useContext(LinksContext);
  if (!url || !/^https?:/i.test(url)) return <span>{children}</span>;
  return (
    <button
      type="button"
      className="cursor-pointer text-accent underline"
      title={url}
      onClick={() => (onLink ? onLink(url) : void transport.openExternal(url).catch(() => {}))}
    >
      {children}
    </button>
  );
}

function Item({ id, children }: { id: string; children?: ReactNode }) {
  const { i18n } = useApp();
  const found = useContext(LinksContext).item?.(id);
  if (!found)
    return (
      <span className="text-fg-muted" title={i18n.t("richtext-item-missing")}>
        {children}
      </span>
    );
  return (
    <button
      type="button"
      className="cursor-pointer rounded-sm border border-border px-1 text-accent"
      onClick={found.open}
    >
      {found.name}
    </button>
  );
}

function Task({ checked }: { checked?: boolean }) {
  const { t } = useApp().i18n;
  return (
    <span role="img" aria-label={t(checked ? "richtext-task-done" : "richtext-task-open")}>
      {checked ? "☑" : "☐"}
    </span>
  );
}

function Image({ url, name }: { url?: string; name: string }) {
  return <Link url={url}>{useApp().i18n.t("llm-image", { name })}</Link>;
}

/** Fixes : les recréer à chaque rendu referait tout le texte, et perdrait le focus. */
const components: Components = {
  a: ({ href, children }) =>
    href?.startsWith(ITEM) ? (
      <Item id={href.slice(ITEM.length)}>{children}</Item>
    ) : (
      <Link url={href}>{children}</Link>
    ),
  img: ({ src, alt }) => (
    <Image url={typeof src === "string" ? src : undefined} name={alt || String(src ?? "")} />
  ),
  // Case d'une liste de tâches : une image, pas un champ inerte.
  input: ({ checked }) => <Task checked={checked} />,
};

/**
 * Markdown écrit par un modèle ou un collègue, donc sans confiance : le HTML brut reste
 * du texte, une image n'est jamais chargée, un lien s'ouvre dans le navigateur.
 */
const Rendered = memo(function Rendered({ text }: { text: string }) {
  return (
    <ReactMarkdown remarkPlugins={plugins} components={components}>
      {text}
    </ReactMarkdown>
  );
});

export function Markdown({ text, onLink, item }: { text: string } & Links) {
  // Un long texte en cours d'arrivée ne bloque pas la fenêtre.
  const shown = useDeferredValue(text);
  const links = useMemo(() => ({ onLink, item }), [onLink, item]);
  return (
    <LinksContext.Provider value={links}>
      <div className="uf-prose select-text">
        <Rendered text={shown} />
      </div>
    </LinksContext.Provider>
  );
}
