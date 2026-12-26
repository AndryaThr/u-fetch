import type { HistoryRow } from "../bindings";
import { useApp } from "../context";
import { formatMs } from "../request/response";

const WIDTH = 300;
const HEIGHT = 48;
const EDGE = 6;

const failed = (row: HistoryRow) => row.status == null || row.status >= 400;

/** Durées des derniers envois, du plus ancien au plus récent ; une croix marque un échec. */
export function Trend({ rows }: { rows: readonly HistoryRow[] }) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  const durations = rows.map((row) => row.durationMs ?? 0);
  const top = Math.max(...durations, 1);
  const step = (WIDTH - 2 * EDGE) / Math.max(rows.length - 1, 1);
  const points = rows.map((row, index) => ({
    row,
    x: EDGE + index * step,
    y: HEIGHT - EDGE - ((HEIGHT - 2 * EDGE) * (row.durationMs ?? 0)) / top,
  }));
  const sorted = [...durations].sort((a, b) => a - b);
  const median = sorted[Math.floor(sorted.length / 2)] ?? 0;
  const failures = rows.filter(failed).length;
  const summary = t("panel-trend-summary", {
    median: formatMs(median, language),
    max: formatMs(top, language),
  });
  return (
    <>
      {/* La liste des envois, plus bas, donne les mêmes valeurs en texte. */}
      <svg
        role="img"
        aria-label={summary}
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        className="w-full text-accent"
      >
        <line
          x1={EDGE}
          x2={WIDTH - EDGE}
          y1={HEIGHT - EDGE}
          y2={HEIGHT - EDGE}
          stroke="var(--uf-color-border)"
        />
        <polyline
          points={points.map(({ x, y }) => `${x},${y}`).join(" ")}
          fill="none"
          stroke="currentColor"
          strokeWidth={2}
          strokeLinejoin="round"
        />
        {points.map(({ row, x, y }) => (
          <g key={row.id}>
            {failed(row) ? (
              <path
                d={`M${x - 3.5} ${y - 3.5}l7 7m0 -7l-7 7`}
                stroke="var(--uf-color-danger)"
                strokeWidth={2}
              />
            ) : null}
            {/* Cible plus large que le trait, pour la bulle. */}
            <rect x={x - step / 2} y={0} width={step} height={HEIGHT} fill="transparent">
              <title>
                {[
                  row.status ?? t("panel-history-failed"),
                  formatMs(row.durationMs ?? 0, language),
                  row.sentAt ? new Date(row.sentAt).toLocaleString(language) : "",
                ].join(" · ")}
              </title>
            </rect>
          </g>
        ))}
      </svg>
      <p className="text-fg-muted">{summary}</p>
      <p className={failures ? "text-danger" : "text-fg-muted"}>
        {t("panel-trend-failures", {
          share: (failures / rows.length).toLocaleString(language, {
            style: "percent",
            maximumFractionDigits: 0,
          }),
          count: failures,
          total: rows.length,
        })}
      </p>
    </>
  );
}
