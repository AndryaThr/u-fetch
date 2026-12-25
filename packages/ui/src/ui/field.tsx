import type { ComponentProps, ReactNode } from "react";
import { cn } from "./cn";

const field =
  "min-w-0 rounded-md border border-input bg-control px-2.5 placeholder:text-fg-muted hover:border-fg-muted";

export function Input({ className, type = "text", ...props }: ComponentProps<"input">) {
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
