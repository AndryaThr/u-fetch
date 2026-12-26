import type { ReactNode } from "react";

/** Partie titrée d'une section du panneau. */
export function Block({
  title,
  action,
  children,
}: {
  title: string;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="flex flex-col gap-1.5 border-b border-border p-3 last:border-b-0">
      <div className="flex min-h-control items-center justify-between gap-2">
        <h3 className="font-semibold">{title}</h3>
        {action}
      </div>
      {children}
    </section>
  );
}
