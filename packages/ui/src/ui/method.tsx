import { cn } from "./cn";
import { useSignal } from "../reactive";
import { themeCues } from "../theme/apply";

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

/** Méthode HTTP en couleur, forme courte (`DEL`, `OPT`) pour tenir en colonne. */
export function Method({ method, className }: { method: string; className?: string }) {
  const cues = useSignal(themeCues);
  const name = method.trim().toUpperCase();
  const short = { DELETE: "DEL", OPTIONS: "OPT" }[name] ?? name.slice(0, 5);
  const shape = cues.shapes[`method.${name.toLowerCase()}`];
  return (
    <span className={cn("text-[0.77em] font-bold tracking-wide", methodColor(name), className)}>
      {shape && <span aria-hidden>{`${shape} `}</span>}
      {short}
    </span>
  );
}
