import { useState } from "react";
import { cn } from "../ui/cn";

export interface Series {
  name: string;
  /** Classes de la courbe et de son repère. */
  stroke: string;
  dot: string;
  values: readonly number[];
}

/**
 * Une mesure au fil du test : une seule échelle, un repère au survol. Le tableau
 * des résultats en donne les valeurs aux lecteurs d'écran.
 */
export function LoadChart({
  title,
  hideTitle = false,
  at,
  series,
  format,
  seconds,
}: {
  title: string;
  /** Titre déjà affiché au-dessus : il ne reste que pour les lecteurs d'écran. */
  hideTitle?: boolean;
  /** Millisecondes depuis le départ, une par point. */
  at: readonly number[];
  series: readonly Series[];
  format(value: number): string;
  seconds(ms: number): string;
}) {
  const [hover, setHover] = useState<number>();
  const start = at[0] ?? 0;
  const end = at.at(-1) ?? 0;
  const span = Math.max(end - start, 1);
  const top = Math.max(...series.flatMap((one) => one.values), Number.MIN_VALUE);
  const x = (index: number) => ((at[index]! - start) / span) * 100;
  const y = (value: number) => 100 - (value / top) * 100;
  // Le nombre de points change pendant le test.
  const index = hover === undefined ? undefined : Math.min(hover, at.length - 1);

  return (
    <figure className="flex flex-col gap-1">
      <figcaption className="flex flex-wrap items-center gap-x-3">
        {!hideTitle && <span className="font-semibold">{title}</span>}
        {series.length > 1 &&
          series.map((one) => (
            <span key={one.name} className="flex items-center gap-1 text-fg-muted">
              <span aria-hidden className={cn("h-0.5 w-3 rounded", one.dot)} />
              {one.name}
            </span>
          ))}
      </figcaption>
      <div className="grid grid-cols-[4.5rem_1fr] gap-x-2 text-fg-muted">
        <div className="flex flex-col justify-between text-right text-[0.85em] tabular-nums">
          <span>{format(top)}</span>
          <span>{format(0)}</span>
        </div>
        <div
          className="relative h-28 border-b border-border"
          onPointerMove={(event) => {
            const box = event.currentTarget.getBoundingClientRect();
            const wanted = start + ((event.clientX - box.left) / Math.max(box.width, 1)) * span;
            const next = at.findIndex((time) => time >= wanted);
            const right = next < 0 ? at.length - 1 : next;
            const nearer = right !== 0 && at[right]! + at[right - 1]! > 2 * wanted;
            setHover(nearer ? right - 1 : right);
          }}
          onPointerLeave={() => setHover(undefined)}
        >
          <svg
            className="absolute inset-0 size-full overflow-visible"
            viewBox="0 0 100 100"
            preserveAspectRatio="none"
            role="img"
            aria-label={title}
          >
            {[0, 50].map((line) => (
              <line
                key={line}
                x1={0}
                x2={100}
                y1={line}
                y2={line}
                className="stroke-border"
                vectorEffect="non-scaling-stroke"
              />
            ))}
            {series.map((one) => (
              <polyline
                key={one.name}
                points={one.values.map((value, i) => `${x(i)},${y(value)}`).join(" ")}
                className={cn("fill-none stroke-2", one.stroke)}
                strokeLinejoin="round"
                strokeLinecap="round"
                vectorEffect="non-scaling-stroke"
              />
            ))}
          </svg>
          {index !== undefined && index >= 0 && (
            <>
              <span
                aria-hidden
                className="pointer-events-none absolute inset-y-0 w-px bg-fg-muted"
                style={{ left: `${x(index)}%` }}
              />
              {series.map((one) => (
                <span
                  key={one.name}
                  aria-hidden
                  className={cn(
                    "pointer-events-none absolute size-2 -translate-1/2 rounded-full ring-2 ring-bg",
                    one.dot,
                  )}
                  style={{ left: `${x(index)}%`, top: `${y(one.values[index] ?? 0)}%` }}
                />
              ))}
              <div
                className={cn(
                  "pointer-events-none absolute top-0 z-10 rounded-md border border-border bg-bg-raised px-2 py-1 whitespace-nowrap text-fg tabular-nums shadow-raised",
                  x(index) > 50 ? "-translate-x-[calc(100%+8px)]" : "translate-x-2",
                )}
                style={{ left: `${x(index)}%` }}
              >
                <span className="text-fg-muted">{seconds(at[index]!)}</span>
                {series.map((one) => (
                  <span key={one.name} className="flex items-center gap-1.5">
                    <span aria-hidden className={cn("h-0.5 w-3 rounded", one.dot)} />
                    <strong>{format(one.values[index] ?? 0)}</strong>
                    {series.length > 1 && <span className="text-fg-muted">{one.name}</span>}
                  </span>
                ))}
              </div>
            </>
          )}
        </div>
        <span />
        <div className="flex justify-between text-[0.85em] tabular-nums">
          <span>{seconds(start)}</span>
          <span>{seconds(end)}</span>
        </div>
      </div>
    </figure>
  );
}
