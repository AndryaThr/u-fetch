import { createEffect, createSignal, Index, on, onCleanup, onMount } from "solid-js";
import { linesUrl } from "./response";

/** Hauteur d'une ligne (px), fixe pour calculer la position sans mesurer. */
const ROW = 18;
/** Au-delà, les navigateurs plafonnent la hauteur d'un élément : défilement mis à l'échelle. */
const MAX_PX = 8_000_000;
/** Lignes par fenêtre demandée au cœur. */
const CHUNK = 1024;
/** Fenêtres gardées en mémoire (mémoire de la webview bornée). */
const MAX_CHUNKS = 8;

/**
 * Visualiseur virtuel des gros bodies (plan 17) : seules les lignes visibles sont
 * dans le DOM ; elles sont lues par fenêtres via `uf://…/lines/{id}`.
 */
export function VirtualViewer(props: {
  execId: number;
  pretty: boolean;
  lines: number;
  label: string;
  /** Lecture d'une fenêtre (remplaçable dans les tests). */
  load?: (start: number, count: number) => Promise<string[]>;
}) {
  let scroller: HTMLDivElement | undefined;
  const [height, setHeight] = createSignal(400);
  const [scrollTop, setScrollTop] = createSignal(0);
  const [version, setVersion] = createSignal(0);
  const cache = new Map<number, string[] | Promise<void>>();
  let disposed = false;
  onCleanup(() => {
    disposed = true;
    cache.clear();
  });
  // Nouvelle réponse ou autre mode : on repart de zéro.
  createEffect(
    on(
      () => [props.execId, props.pretty],
      () => {
        cache.clear();
        setVersion((v) => v + 1);
      },
      { defer: true },
    ),
  );
  const load =
    props.load ??
    ((start: number, count: number) =>
      fetch(linesUrl(props.execId, start, count, props.pretty)).then(
        (response) => response.json() as Promise<string[]>,
      ));

  const chunk = (n: number): string[] | undefined => {
    const hit = cache.get(n);
    if (Array.isArray(hit)) return hit;
    if (!hit) {
      cache.set(
        n,
        load(n * CHUNK, CHUNK)
          .then((lines) => {
            if (disposed) return;
            cache.set(n, lines);
            while (cache.size > MAX_CHUNKS) cache.delete(cache.keys().next().value!);
            setVersion((v) => v + 1);
          })
          .catch(() => {
            cache.delete(n);
          }),
      );
    }
    return undefined;
  };

  const visible = () => Math.ceil(height() / ROW) + 1;
  const spacer = () => Math.min(props.lines * ROW, MAX_PX);
  const first = () => {
    const range = spacer() - height();
    const ratio = range > 0 ? scrollTop() / range : 0;
    return Math.floor(ratio * Math.max(0, props.lines - visible() + 1));
  };
  const rows = () => {
    void version();
    const start = first();
    const out: { number: number; text: string }[] = [];
    for (let i = 0; i < visible() && start + i < props.lines; i++) {
      const line = start + i;
      const lines = chunk(Math.floor(line / CHUNK));
      out.push({ number: line + 1, text: lines ? (lines[line % CHUNK] ?? "") : "…" });
    }
    return out;
  };

  onMount(() => {
    const element = scroller;
    if (!element) return;
    setHeight(element.clientHeight || 400);
    const observer = new ResizeObserver(() => setHeight(element.clientHeight || 400));
    observer.observe(element);
    onCleanup(() => observer.disconnect());
  });

  return (
    <div
      ref={(el) => (scroller = el)}
      class="uf-virtual-viewer"
      data-zone="output"
      tabIndex={0}
      role="region"
      aria-label={props.label}
      onScroll={(event) => setScrollTop(event.currentTarget.scrollTop)}
    >
      <div style={{ height: `${spacer()}px` }} />
      <div class="uf-virtual-rows" style={{ transform: `translateY(${scrollTop()}px)` }}>
        <Index each={rows()}>
          {(row) => (
            <div class="uf-virtual-row" style={{ height: `${ROW}px` }}>
              <span class="uf-virtual-number">{row().number}</span>
              <span>{row().text}</span>
            </div>
          )}
        </Index>
      </div>
    </div>
  );
}
