import type { ComponentProps } from "react";
import { Group, Panel, Separator } from "react-resizable-panels";
import { cn } from "./cn";

export { Group as PanelGroup, Panel };

/**
 * Trait de 1 px entre deux zones, en accent au survol. La bibliothèque élargit
 * d'elle-même la surface qui répond au pointeur.
 */
export function PanelHandle({
  orientation,
  className,
  ...props
}: ComponentProps<typeof Separator> & { orientation: "horizontal" | "vertical" }) {
  return (
    <Separator
      className={cn(
        "relative shrink-0 bg-border outline-none",
        "after:absolute after:z-10 after:bg-accent after:opacity-0 after:transition-opacity focus-visible:after:opacity-100 data-[separator=active]:after:opacity-100 data-[separator=hover]:after:opacity-100",
        orientation === "horizontal"
          ? "w-px after:inset-y-0 after:-left-px after:w-[3px]"
          : "h-px after:inset-x-0 after:-top-px after:h-[3px]",
        className,
      )}
      {...props}
    />
  );
}
