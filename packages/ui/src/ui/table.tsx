import type { ReactNode } from "react";
import { useApp } from "../context";
import { cn } from "./cn";

/** Tableau de données ; une colonne `…-column` ou `…-actions` n'a de titre que pour les lecteurs d'écran. */
export function DataTable({
  columns,
  label,
  className,
  children,
}: {
  /** Clés de traduction des titres. */
  columns: readonly string[];
  label?: string;
  className?: string;
  children: ReactNode;
}) {
  const { t } = useApp().i18n;
  return (
    <table className={cn("w-full", className)} aria-label={label}>
      <thead>
        <tr className="border-b border-border text-left text-fg-muted">
          {columns.map((id) => (
            <th key={id} scope="col" className="h-row px-2 font-normal whitespace-nowrap">
              <span className={cn(/-(column|actions)$/.test(id) && "sr-only")}>{t(id)}</span>
            </th>
          ))}
        </tr>
      </thead>
      <tbody>{children}</tbody>
    </table>
  );
}
