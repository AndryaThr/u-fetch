import * as Radix from "@radix-ui/react-switch";
import type { ComponentProps } from "react";
import { cn } from "./cn";

/** Interrupteur (shadcn/ui) : un réglage qui prend effet aussitôt. */
export function Switch({ className, ...props }: ComponentProps<typeof Radix.Root>) {
  return (
    <Radix.Root
      className={cn(
        "inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border border-fg-muted bg-bg-subtle p-0.5 transition-colors data-[state=checked]:border-accent data-[state=checked]:bg-accent",
        className,
      )}
      {...props}
    >
      <Radix.Thumb className="block size-3.5 rounded-full bg-fg-muted transition-transform data-[state=checked]:translate-x-4 data-[state=checked]:bg-accent-fg" />
    </Radix.Root>
  );
}
