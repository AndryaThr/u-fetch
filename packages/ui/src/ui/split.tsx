import type { ReactNode } from "react";
import { useApp } from "../context";
import { Panel, PanelGroup, PanelHandle } from "./resizable";

/**
 * Deux zones voisines, séparées par une poignée. La taille de l'une, en pixels,
 * est gardée d'une fois à l'autre sous `id` ; l'autre prend le reste.
 */
export function Split({
  id,
  size,
  sized = "start",
  orientation = "horizontal",
  children: [start, end],
}: {
  id: string;
  /** Taille de départ. */
  size: number;
  /** Zone dont la taille est gardée. */
  sized?: "start" | "end";
  orientation?: "horizontal" | "vertical";
  children: [ReactNode, ReactNode | false | undefined];
}) {
  const { i18n, panes } = useApp();
  const keep = {
    defaultSize: panes.get(id) ?? size,
    minSize: orientation === "horizontal" ? 140 : 80,
    maxSize: "75%",
    groupResizeBehavior: "preserve-pixel-size",
    onResize: ({ inPixels }: { inPixels: number }) => panes.set(id, Math.round(inPixels)),
  } as const;
  return (
    <PanelGroup orientation={orientation} className="min-h-0 flex-1">
      <Panel id={`${id}-start`} className="flex" {...(sized === "start" ? keep : { minSize: 120 })}>
        {start}
      </Panel>
      {end && (
        <>
          <PanelHandle orientation={orientation} aria-label={i18n.t("pane-resize")} />
          <Panel id={`${id}-end`} className="flex" {...(sized === "end" ? keep : { minSize: 120 })}>
            {end}
          </Panel>
        </>
      )}
    </PanelGroup>
  );
}
