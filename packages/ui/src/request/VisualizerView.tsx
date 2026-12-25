import { useMemo, useState } from "react";
import type { Visualizer } from "../bindings";
import { ScriptFrame } from "./ScriptFrame";
import { visualizerDocument } from "./visualizerDocument";

/** Rendu du gabarit dans une page isolée, qui ne reçoit que les données de cette réponse. */
export function VisualizerView({
  visualizer,
  title,
  allowedOrigins = [],
}: {
  visualizer: Visualizer;
  title: string;
  allowedOrigins?: readonly string[];
}) {
  const [height, setHeight] = useState(320);
  const html = useMemo(
    () => visualizerDocument(visualizer, allowedOrigins),
    [visualizer, allowedOrigins],
  );
  return (
    <ScriptFrame
      html={html}
      title={title}
      className="w-full rounded border border-border bg-bg"
      style={{ height }}
      onMessage={(message, reply) => {
        if (message.source !== "uf-visualizer") return;
        if (message.type === "resize" && typeof message.height === "number") {
          setHeight(Math.min(4000, Math.max(60, Math.ceil(message.height))));
        } else if (message.type === "pm.getData") {
          reply({ type: "data", data: visualizer.data });
        }
      }}
    />
  );
}
