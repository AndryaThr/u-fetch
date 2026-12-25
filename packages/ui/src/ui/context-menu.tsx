import * as Radix from "@radix-ui/react-context-menu";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "./cn";
import { MENU, MENU_ITEM } from "./menu";

/** Menu du clic droit (ou Maj+F10) sur `children`. */
export function ContextMenu({ items, children }: { items: ReactNode; children: ReactNode }) {
  return (
    <Radix.Root>
      <Radix.Trigger asChild>{children}</Radix.Trigger>
      <Radix.Portal>
        <Radix.Content data-zone="ui" className={MENU}>
          {items}
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}

export function ContextMenuItem({ className, ...props }: ComponentProps<typeof Radix.Item>) {
  return <Radix.Item className={cn(MENU_ITEM, className)} {...props} />;
}

export function ContextMenuSeparator() {
  return <Radix.Separator className="my-1 h-px bg-border" />;
}
