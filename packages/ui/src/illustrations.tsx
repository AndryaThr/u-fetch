import { createResource } from "solid-js";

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
export function Illustration(props: { name: IllustrationName }) {
  const [svg] = createResource(
    () => props.name,
    (name) => loaders[`../../../assets/illustrations/${name}.svg`]?.() ?? Promise.resolve(""),
  );
  return <div class="uf-illustration" aria-hidden="true" innerHTML={svg() ?? ""} />;
}
