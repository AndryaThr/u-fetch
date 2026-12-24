import { useEffect, useMemo, useRef, useState } from "react";
import type { Visualizer } from "../bindings";
import { visualizerDocument } from "./visualizerDocument";

/**
 * Rendu du gabarit dans une iframe opaque : `sandbox="allow-scripts"` sans
 * `allow-same-origin` → aucun accès à la fenêtre parente ni à l'IPC Tauri.
 * Le parent ne répond qu'aux messages de CETTE iframe et seulement avec ses données.
 */
export function VisualizerView({
  visualizer,
  title,
  allowedOrigins = [],
}: {
  visualizer: Visualizer;
  title: string;
  allowedOrigins?: readonly string[];
}) {
  const frame = useRef<HTMLIFrameElement>(null);
  const [height, setHeight] = useState(320);
  const document = useMemo(
    () => visualizerDocument(visualizer, allowedOrigins),
    [visualizer, allowedOrigins],
  );
  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      const source = frame.current?.contentWindow;
      // Filtre : message de cette iframe uniquement, type connu seulement.
      if (!source || event.source !== source) return;
      const message = event.data as { source?: string; type?: string; height?: number } | null;
      if (!message || message.source !== "uf-visualizer") return;
      if (message.type === "resize" && typeof message.height === "number") {
        setHeight(Math.min(4000, Math.max(60, Math.ceil(message.height))));
      } else if (message.type === "pm.getData") {
        source.postMessage({ source: "uf-parent", type: "data", data: visualizer.data }, "*");
      }
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, [visualizer.data]);
  return (
    <iframe
      ref={frame}
      title={title}
      sandbox="allow-scripts"
      srcDoc={document}
      className="w-full rounded border border-border bg-bg"
      style={{ height }}
    />
  );
}
