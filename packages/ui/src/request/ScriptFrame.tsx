import { useEffect, useEffectEvent, useRef, type CSSProperties } from "react";
import { useApp } from "../context";

/**
 * Affiche un document dont les scripts tournent, dans une page isolée (`frame.html`) :
 * ni accès à la fenêtre parente, ni à l'IPC, ni aux données de l'application.
 */
export function ScriptFrame({
  html,
  title,
  className,
  style,
  onMessage,
}: {
  html: string;
  title: string;
  className?: string;
  style?: CSSProperties;
  /** Message de CETTE page seulement ; `reply` lui répond. */
  onMessage?(message: Record<string, unknown>, reply: (message: object) => void): void;
}) {
  const { frame: src } = useApp().transport;
  const frame = useRef<HTMLIFrameElement>(null);
  const received = useEffectEvent((message: Record<string, unknown>) => {
    // L'origine d'une page isolée est opaque : elle ne se nomme pas.
    const reply = (data: object) =>
      frame.current?.contentWindow?.postMessage({ source: "uf-parent", ...data }, "*");
    if (message.source === "uf-frame" && message.type === "ready") {
      reply({ type: "document", html });
    } else onMessage?.(message, reply);
  });
  useEffect(() => {
    const listen = ({ source, data }: MessageEvent<unknown>) => {
      if (!source || source !== frame.current?.contentWindow) return;
      if (data && typeof data === "object") received(data as Record<string, unknown>);
    };
    window.addEventListener("message", listen);
    return () => window.removeEventListener("message", listen);
  }, []);
  // Un nouveau document repart d'une page neuve.
  return (
    <iframe key={html} ref={frame} src={src} title={title} className={className} style={style} />
  );
}
