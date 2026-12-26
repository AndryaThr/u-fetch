import { Pills } from "./TemplateInput";
import { NEUTRAL, useVariables, useVariableScope } from "./scope";

interface Props {
  text: string;
  /** Élément dont les variables s'appliquent ; absent : celui qui est ouvert, s'il y en a un. */
  collectionId?: string;
  path?: string;
}

/**
 * Texte à lire dont chaque `{{variable}}` est une pastille, avec son état et sa valeur
 * au survol. Copié, il garde ses accolades.
 */
export function TemplateText({ text, collectionId, path }: Props) {
  const scope = useVariableScope();
  if (!text.includes("{{")) return <>{text}</>;
  if (collectionId !== undefined && path !== undefined)
    return <Resolved text={text} collectionId={collectionId} path={path} />;
  if (scope) return <Resolved text={text} {...scope} />;
  return <Pills text={text} variables={NEUTRAL} readOnly />;
}

function Resolved({
  text,
  collectionId,
  path,
  runtime,
}: {
  text: string;
  collectionId: string;
  path: string;
  runtime?: boolean;
}) {
  const variables = useVariables(collectionId, path, text, runtime);
  return <Pills text={text} variables={variables} readOnly />;
}

/**
 * Fichier qui répond pour chaque élément : le premier de son dossier. Les variables sont
 * les mêmes dans un dossier, et une longue liste ne fait alors qu'un appel par dossier.
 */
export function sharedPaths(entries: readonly { path: string }[]): (path: string) => string {
  const folder = (path: string) => path.slice(0, path.lastIndexOf("/") + 1);
  const first = new Map<string, string>();
  for (const { path } of entries) if (!first.has(folder(path))) first.set(folder(path), path);
  return (path) => first.get(folder(path)) ?? path;
}
