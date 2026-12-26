import * as Radix from "@radix-ui/react-dropdown-menu";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "./cn";

export const MENU =
  "uf-anim-drop z-50 min-w-44 rounded-md border border-border bg-bg-raised p-1 text-fg shadow-raised";
export const MENU_ITEM =
  "flex h-row cursor-pointer items-center gap-2 rounded-sm px-2 outline-none data-disabled:cursor-default data-disabled:opacity-50 data-highlighted:bg-bg-hover";

/**
 * Menu déroulant ; `open` / `onOpenChange` pour l'ouvrir au clavier depuis ailleurs,
 * et `returnFocus` pour rendre alors le focus ailleurs qu'au déclencheur.
 */
export function Menu({
  trigger,
  children,
  returnFocus,
  ...props
}: { trigger: ReactNode; returnFocus?(): void } & ComponentProps<typeof Radix.Root>) {
  return (
    <Radix.Root {...props}>
      <Radix.Trigger asChild>{trigger}</Radix.Trigger>
      <Radix.Portal>
        <Radix.Content
          data-zone="ui"
          align="start"
          sideOffset={4}
          onCloseAutoFocus={(event) => {
            if (!returnFocus) return;
            event.preventDefault();
            returnFocus();
          }}
          className={MENU}
        >
          {children}
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}

export function MenuItem({ className, ...props }: ComponentProps<typeof Radix.Item>) {
  return <Radix.Item className={cn(MENU_ITEM, className)} {...props} />;
}
