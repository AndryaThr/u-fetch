import { cn } from "./cn";
import { useSignal } from "../reactive";
import { themeCues, type ThemeCues } from "../theme/apply";

// Classes écrites en entier : Tailwind ne voit pas les noms composés.
const COLORS: Record<string, string> = {
  GET: "text-method-get",
  POST: "text-method-post",
  PUT: "text-method-put",
  PATCH: "text-method-patch",
  DELETE: "text-method-delete",
  HEAD: "text-method-head",
  OPTIONS: "text-method-options",
};

export const methodColor = (method: string) => COLORS[method.trim().toUpperCase()] ?? "text-fg";

/**
 * Méthode HTTP dans une pastille à sa couleur, forme courte (`DEL`, `OPT`) pour tenir
 * en colonne. Le texte prend le fond du schéma : le contraste contrôlé est le même.
 */
export function Method({
  method,
  className,
  cues,
}: {
  method: string;
  className?: string;
  /** Formes d'un schéma montré sans être appliqué ; sinon celles du schéma en cours. */
  cues?: ThemeCues;
}) {
  const applied = useSignal(themeCues);
  const name = method.trim().toUpperCase();
  const short = { DELETE: "DEL", OPTIONS: "OPT" }[name] ?? name.slice(0, 5);
  const shape = (cues ?? applied).shapes[`method.${name.toLowerCase()}`];
  return (
    <span className={cn("uf-method", methodColor(name), className)}>
      <span>
        {shape && <span aria-hidden>{`${shape} `}</span>}
        {short}
      </span>
    </span>
  );
}
