import * as Radix from "@radix-ui/react-dropdown-menu";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "./cn";

/** Menu déroulant ; `open` / `onOpenChange` pour l'ouvrir au clavier depuis ailleurs. */
export function Menu({
  trigger,
  children,
  ...props
}: { trigger: ReactNode } & ComponentProps<typeof Radix.Root>) {
  return (
    <Radix.Root {...props}>
      <Radix.Trigger asChild>{trigger}</Radix.Trigger>
      <Radix.Portal>
        <Radix.Content
          data-zone="ui"
          align="start"
          sideOffset={4}
          className="z-50 min-w-44 rounded-md border border-border bg-bg-raised p-1 text-fg shadow-raised"
        >
          {children}
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}

export function MenuItem({ className, ...props }: ComponentProps<typeof Radix.Item>) {
  return (
    <Radix.Item
      className={cn(
        "flex h-row cursor-pointer items-center gap-2 rounded-sm px-2 outline-none data-highlighted:bg-bg-hover",
        className,
      )}
      {...props}
    />
  );
}
