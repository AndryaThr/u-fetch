import { useEffect, useState } from "react";

// Source unique : assets/illustrations/*.svg. Chargées à la demande (un fichier
// par illustration dans le build), couleurs par currentColor et variables --uf-*.
const loaders = import.meta.glob<string>("../../../assets/illustrations/*.svg", {
  query: "?raw",
  import: "default",
});

export const ILLUSTRATIONS = [
  "no-collection",
  "empty-collection",
  "no-history",
  "no-response",
  "empty-search",
  "offline",
  "load-error",
  "collection-missing",
  "welcome",
] as const;
export type IllustrationName = (typeof ILLUSTRATIONS)[number];

/** Illustration d'état vide, décorative : le message est porté par le texte voisin. */
export function Illustration({ name }: { name: IllustrationName }) {
  const [svg, setSvg] = useState("");
  useEffect(() => {
    let current = true;
    void loaders[`../../../assets/illustrations/${name}.svg`]?.().then((text) => {
      if (current) setSvg(text);
    });
    return () => {
      current = false;
    };
  }, [name]);
  // Contenu local, figé au build : aucune donnée externe n'est injectée.
  return (
    <div
      className="size-20 text-fg-muted [&>svg]:size-full"
      aria-hidden="true"
      dangerouslySetInnerHTML={{ __html: svg }}
    />
  );
}
