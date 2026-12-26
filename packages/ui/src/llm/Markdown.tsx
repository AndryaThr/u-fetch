import { createContext, memo, useContext, useDeferredValue, useMemo, type ReactNode } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import type { Nodes, PhrasingContent, Root } from "mdast";
import remarkGfm from "remark-gfm";
import { useApp } from "../context";
import { tokensOf } from "../variables/lookup";
import { TemplateText } from "../variables/TemplateText";

/** Met chaque `{{variable}}` du texte dans un élément `var` ; le code reste tel quel. */
function remarkVariables() {
  const split = (text: string): PhrasingContent[] => {
    const tokens = tokensOf(text);
    const plain = (from?: number, to?: number): PhrasingContent[] => {
      const value = text.slice(from, to);
      return value ? [{ type: "text", value }] : [];
    };
    return [
      ...tokens.flatMap(({ start, end }, index) => [
        ...plain(tokens[index - 1]?.end ?? 0, start),
        {
          type: "emphasis" as const,
          data: { hName: "var" },
          children: plain(start, end),
        },
      ]),
      ...plain(tokens.at(-1)?.end ?? 0),
    ];
  };
  const visit = (node: Nodes) => {
    if (!("children" in node)) return;
    node.children.forEach(visit);
    (node as { children: Nodes[] }).children = node.children.flatMap((child): Nodes[] =>
      child.type === "text" && child.value.includes("{{") ? split(child.value) : [child],
    );
  };
  return (tree: Root) => visit(tree);
}

const plugins = [remarkGfm];
const withVariables = [remarkGfm, remarkVariables];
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
  var: ({ children }) => <TemplateText text={String(children)} />,
};

/**
 * Markdown écrit par un modèle ou un collègue, donc sans confiance : le HTML brut reste
 * du texte, une image n'est jamais chargée, un lien s'ouvre dans le navigateur.
 */
const Rendered = memo(function Rendered({
  text,
  variables,
}: {
  text: string;
  variables?: boolean;
}) {
  return (
    <ReactMarkdown remarkPlugins={variables ? withVariables : plugins} components={components}>
      {text}
    </ReactMarkdown>
  );
});

export function Markdown({
  text,
  variables,
  onLink,
  item,
}: {
  text: string;
  /** Montre les `{{variables}}` en pastilles : texte de la collection, pas d'un modèle. */
  variables?: boolean;
} & Links) {
  // Un long texte en cours d'arrivée ne bloque pas la fenêtre.
  const shown = useDeferredValue(text);
  const links = useMemo(() => ({ onLink, item }), [onLink, item]);
  return (
    <LinksContext.Provider value={links}>
      <div className="uf-prose select-text">
        <Rendered text={shown} variables={variables} />
      </div>
    </LinksContext.Provider>
  );
}
