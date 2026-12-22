import type { ComponentProps } from "react";
import { cn } from "./cn";

const field =
  "min-w-0 rounded-md border border-border bg-bg px-2.5 placeholder:text-fg-muted hover:border-fg-muted";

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
  return <select className={cn(field, "h-control cursor-pointer pr-1", className)} {...props} />;
}
