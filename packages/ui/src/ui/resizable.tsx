import type { ComponentProps } from "react";
import { Group, Panel, Separator } from "react-resizable-panels";
import { cn } from "./cn";

export { Group as PanelGroup, Panel };

/** Le vide de 8 px entre deux cartes sert de poignée ; un trait paraît au survol. */
export function PanelHandle({
  orientation,
  className,
  ...props
}: ComponentProps<typeof Separator> & { orientation: "horizontal" | "vertical" }) {
  return (
    <Separator
      className={cn(
        "group flex shrink-0 items-center justify-center outline-none",
        orientation === "horizontal" ? "w-2" : "h-2",
        className,
      )}
      {...props}
    >
      <span
        className={cn(
          "rounded-full bg-accent opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100 group-data-[separator=active]:opacity-100",
          orientation === "horizontal" ? "h-10 w-0.5" : "h-0.5 w-10",
        )}
      />
    </Separator>
  );
}
