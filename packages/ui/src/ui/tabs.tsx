import * as Radix from "@radix-ui/react-tabs";
import type { ComponentProps } from "react";
import { cn } from "./cn";

export function Tabs({ className, ...props }: ComponentProps<typeof Radix.Root>) {
  return <Radix.Root className={cn("flex min-h-0 flex-1 flex-col", className)} {...props} />;
}

export function TabsList({ className, ...props }: ComponentProps<typeof Radix.List>) {
  return (
    <Radix.List
      className={cn(
        "flex min-w-0 items-center gap-1 overflow-x-auto [scrollbar-width:none]",
        className,
      )}
      {...props}
    />
  );
}

export function TabsTrigger({ className, ...props }: ComponentProps<typeof Radix.Trigger>) {
  return (
    <Radix.Trigger
      className={cn(
        "flex h-7 shrink-0 cursor-pointer items-center gap-1.5 rounded-md px-2.5 text-fg-muted hover:bg-bg-hover hover:text-fg data-[state=active]:bg-bg-selected data-[state=active]:text-fg",
        className,
      )}
      {...props}
    />
  );
}

export function TabsContent({ className, ...props }: ComponentProps<typeof Radix.Content>) {
  return (
    <Radix.Content
      className={cn("min-h-0 flex-1 overflow-auto data-[state=inactive]:hidden", className)}
      {...props}
    />
  );
}
