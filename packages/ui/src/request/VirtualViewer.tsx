import { useEffect, useRef, useState } from "react";
import { useApp } from "../context";
import { cn } from "../ui/cn";
import { linesPath } from "./response";
import { tabSizeOf, type ResponseDisplay } from "./ResponseFormat";

/** Hauteur d'une ligne (px), fixe pour calculer la position sans mesurer. */
const ROW = 18;
/** Au-delà, les navigateurs plafonnent la hauteur d'un élément : défilement mis à l'échelle. */
const MAX_PX = 8_000_000;
/** Lignes par fenêtre demandée au cœur. */
const CHUNK = 1024;
/** Fenêtres gardées en mémoire (mémoire de la webview bornée). */
const MAX_CHUNKS = 8;

/**
 * Visualiseur virtuel des gros bodies (plan 17) : seules les lignes visibles
 * sont dans le DOM, lues par fenêtres via `readBody`. À monter avec
 * une `key` par réponse et par mode : les fenêtres lues lui appartiennent.
 */
export function VirtualViewer({
  execId,
  view,
  lines,
  label,
  display,
}: {
  execId: number;
  /** Vue préparée par `responseLines`. */
  view: string;
  lines: number;
  label: string;
  display: ResponseDisplay;
}) {
  const { transport } = useApp();
  const scroller = useRef<HTMLDivElement>(null);
  const pending = useRef(new Set<number>());
  const [chunks, setChunks] = useState<ReadonlyMap<number, string[]>>(new Map());
  const [height, setHeight] = useState(400);
  const [scrollTop, setScrollTop] = useState(0);

  useEffect(() => {
    const element = scroller.current!;
    const observer = new ResizeObserver(() => setHeight(element.clientHeight || 400));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const visible = Math.ceil(height / ROW) + 1;
  const spacer = Math.min(lines * ROW, MAX_PX);
  const range = spacer - height;
  const ratio = range > 0 ? Math.min(1, scrollTop / range) : 0;
  const first = Math.floor(ratio * Math.max(0, lines - visible + 1));
  const last = Math.max(first, Math.min(lines, first + visible) - 1);
  const from = Math.floor(first / CHUNK);
  const to = Math.floor(last / CHUNK);

  useEffect(() => {
    for (const n of new Set([from, to])) {
      if (chunks.has(n) || pending.current.has(n)) continue;
      pending.current.add(n);
      transport
        .readBody(linesPath(execId, n * CHUNK, CHUNK, view))
        .then((response) => response.json() as Promise<string[]>)
        .then((text) =>
          setChunks((map) => {
            const next = new Map(map).set(n, text);
            while (next.size > MAX_CHUNKS) next.delete(next.keys().next().value!);
            return next;
          }),
        )
        .catch(() => {})
        .finally(() => pending.current.delete(n));
    }
  }, [transport, chunks, from, to, execId, view]);

  return (
    <div
      ref={scroller}
      data-zone="output"
      tabIndex={0}
      role="region"
      aria-label={label}
      className={cn("relative h-full overflow-auto", !display.lineNumbers && "pl-3")}
      style={{ tabSize: tabSizeOf(display) }}
      onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
    >
      <div style={{ height: spacer }} />
      <div className="absolute inset-x-0 top-0" style={{ transform: `translateY(${scrollTop}px)` }}>
        {Array.from({ length: last - first + 1 }, (_, i) => {
          const line = first + i;
          return (
            <div key={i} className="flex gap-4 whitespace-pre" style={{ height: ROW }}>
              {display.lineNumbers && (
                <span className="w-16 shrink-0 text-right text-fg-muted select-none">
                  {line + 1}
                </span>
              )}
              <span>{chunks.get(Math.floor(line / CHUNK))?.[line % CHUNK] ?? "…"}</span>
            </div>
          );
        })}
      </div>
    </div>
  );
}
