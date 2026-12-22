import type { ComponentProps } from "react";
import { cn } from "./cn";

/**
 * Zone de l'interface (plan 77, §4.2) : à angles droits et sans marge. Les zones
 * se touchent ; un trait de 1 px les sépare, posé par la poignée ou par la voisine.
 * Le fond est `bg`, la surface sur laquelle le contraste des textes est contrôlé.
 */
export function Pane({ className, ...props }: ComponentProps<"section">) {
  return (
    <section
      className={cn("flex min-h-0 min-w-0 flex-col overflow-hidden bg-bg", className)}
      {...props}
    />
  );
}

/** En-tête de zone : titre à gauche, actions à droite. */
export function PaneHeader({ className, ...props }: ComponentProps<"header">) {
  return (
    <header
      className={cn(
        "flex min-h-10 shrink-0 items-center gap-2 border-b border-border px-3",
        className,
      )}
      {...props}
    />
  );
}

export function PaneTitle({ className, ...props }: ComponentProps<"h2">) {
  return <h2 className={cn("min-w-0 flex-1 truncate font-semibold", className)} {...props} />;
}
