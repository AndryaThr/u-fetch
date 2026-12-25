import type { ReactNode } from "react";
import { cn } from "./cn";

/** Choix d'une option parmi quelques-unes, toutes visibles (boutons radio natifs). */
export function Choices<T extends string>({
  label,
  name,
  value,
  options,
  onChange,
  describedBy,
  className,
  itemClassName,
}: {
  label: string;
  /** Nom du groupe de boutons radio, unique dans la page. */
  name: string;
  value: T | undefined;
  options: readonly { value: T; label: string; content?: ReactNode }[];
  onChange(value: T): void;
  describedBy?: string;
  className?: string;
  itemClassName?: string;
}) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      aria-describedby={describedBy}
      className={cn("flex flex-wrap gap-1.5", className)}
    >
      {options.map((option) => (
        <label
          key={option.value}
          className={cn(
            "relative flex min-h-control cursor-pointer items-center gap-2 rounded-md border border-input bg-control px-3 hover:bg-bg-hover has-checked:border-accent has-checked:bg-bg-selected has-checked:ring-1 has-checked:ring-accent has-focus-visible:outline-2 has-focus-visible:outline-focus",
            itemClassName,
          )}
        >
          <input
            type="radio"
            className="sr-only!"
            name={name}
            value={option.value}
            checked={option.value === value}
            onChange={() => onChange(option.value)}
          />
          {option.content}
          <span className="truncate">{option.label}</span>
        </label>
      ))}
    </div>
  );
}
