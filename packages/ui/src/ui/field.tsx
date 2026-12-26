import type { ComponentProps, ReactNode } from "react";
import { TemplateInput } from "../variables/TemplateInput";
import { useVariableScope } from "../variables/scope";
import { cn } from "./cn";

const field =
  "min-w-0 rounded-md border border-input bg-control px-2.5 placeholder:text-fg-muted hover:border-fg-muted";

/**
 * Champ d'une ligne. Dans un élément de collection, un texte contrôlé montre ses
 * `{{variables}}` en pastilles et les complète.
 */
export function Input({ className, type = "text", ...props }: ComponentProps<"input">) {
  const scoped = useVariableScope() !== undefined;
  const { value, list, readOnly } = props;
  if (scoped && /^(text|password)$/.test(type) && typeof value === "string" && !list && !readOnly)
    return (
      <TemplateInput
        {...props}
        type={type}
        value={value}
        className={cn(
          field,
          "h-control has-focus-visible:border-focus has-aria-invalid:border-danger has-disabled:opacity-50",
          className,
          "px-0",
        )}
        inputClassName="rounded-[inherit] px-2.5 placeholder:text-fg-muted"
      />
    );
  return (
    <input
      type={type}
      spellCheck={false}
      autoComplete="off"
      className={cn(field, "h-control", className)}
      {...props}
    />
  );
}

export function Textarea({ className, ...props }: ComponentProps<"textarea">) {
  return <textarea spellCheck={false} className={cn(field, "py-2", className)} {...props} />;
}

/** Liste native : clavier, lecteur d'écran et longues listes gérés par la plateforme. */
export function Select({ className, ...props }: ComponentProps<"select">) {
  return <select className={cn(field, "h-control cursor-pointer pr-6", className)} {...props} />;
}

/** Libellé à gauche, champ à droite ; empilés quand la zone est étroite. */
export function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="grid grid-cols-[repeat(auto-fit,minmax(min(200px,100%),1fr))] items-center gap-x-3 gap-y-1">
      <span>{label}</span>
      {children}
    </label>
  );
}
