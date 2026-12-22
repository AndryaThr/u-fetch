import type { ComponentProps } from "react";
import { cn } from "./cn";

/**
 * Carte : unité de la disposition (plan 77, D5). Chaque zone de l'interface est
 * une carte posée sur le fond `bg-subtle`, séparée des autres par un vide de 8 px.
 * Le fond est `bg`, la surface sur laquelle le contraste des textes est contrôlé.
 */
export function Card({ className, ...props }: ComponentProps<"section">) {
  return (
    <section
      className={cn(
        "flex min-h-0 min-w-0 flex-col overflow-hidden rounded-lg border border-border bg-bg",
        className,
      )}
      {...props}
    />
  );
}

/** En-tête de carte : titre à gauche, actions à droite. */
export function CardHeader({ className, ...props }: ComponentProps<"header">) {
  return (
    <header
      className={cn(
        "flex min-h-11 shrink-0 items-center gap-2 border-b border-border px-3",
        className,
      )}
      {...props}
    />
  );
}

export function CardTitle({ className, ...props }: ComponentProps<"h2">) {
  return <h2 className={cn("min-w-0 flex-1 truncate font-semibold", className)} {...props} />;
}
