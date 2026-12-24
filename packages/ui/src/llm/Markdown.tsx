import { memo, useDeferredValue } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { useApp } from "../context";

const plugins = [remarkGfm];

/**
 * Markdown écrit par un modèle, donc sans confiance : le HTML brut reste du
 * texte, une image n'est jamais chargée, un lien s'ouvre dans le navigateur.
 */
function Rendered({ text }: { text: string }) {
  const { transport, i18n } = useApp();
  const open = (url: string) => void transport.openExternal(url).catch(() => {});
  const link = (url: string | undefined, label: React.ReactNode) =>
    url && /^https?:/i.test(url) ? (
      <button
        type="button"
        className="cursor-pointer text-accent underline"
        title={url}
        onClick={() => open(url)}
      >
        {label}
      </button>
    ) : (
      <span>{label}</span>
    );
  const components: Components = {
    a: ({ href, children }) => link(href, children),
    img: ({ src, alt }) =>
      link(
        typeof src === "string" ? src : undefined,
        i18n.t("llm-image", { name: alt || String(src ?? "") }),
      ),
  };
  return (
    <ReactMarkdown remarkPlugins={plugins} components={components}>
      {text}
    </ReactMarkdown>
  );
}

const Stable = memo(Rendered);

export function Markdown({ text }: { text: string }) {
  // Un long texte en cours d'arrivée ne bloque pas la fenêtre.
  const shown = useDeferredValue(text);
  return (
    <div className="flex flex-col gap-2 leading-relaxed break-words select-text [&_blockquote]:border-l-2 [&_blockquote]:border-border [&_blockquote]:pl-3 [&_code]:font-editor [&_h1]:text-[1.3em] [&_h1]:font-semibold [&_h2]:text-[1.15em] [&_h2]:font-semibold [&_h3]:font-semibold [&_ol]:list-decimal [&_ol]:pl-6 [&_pre]:overflow-x-auto [&_pre]:rounded-md [&_pre]:bg-bg-subtle [&_pre]:p-2 [&_td]:border [&_td]:border-border [&_td]:px-2 [&_th]:border [&_th]:border-border [&_th]:px-2 [&_ul]:list-disc [&_ul]:pl-6">
      <Stable text={shown} />
    </div>
  );
}
