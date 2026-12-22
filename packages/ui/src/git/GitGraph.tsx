import type { LaneRow } from "../bindings";

/** Hauteur d'une ligne d'historique et largeur d'une colonne du graphe (px). */
const ROW_HEIGHT = 28;
const COLUMN = 12;

/** Couleurs des branches : celles de la coloration syntaxique du schéma (plan 10). */
const PALETTE = [
  "keyword",
  "string",
  "function",
  "number",
  "tag",
  "variable",
  "attribute",
  "property",
];
const laneColor = (index: number) => `var(--uf-syntax-${PALETTE[index % PALETTE.length]})`;
const x = (column: number) => column * COLUMN + COLUMN / 2;

/** Graphe d'une ligne : segments calculés par le cœur, dessinés en SVG. */
export function GraphCell({ row, width }: { row: LaneRow; width: number }) {
  const half = ROW_HEIGHT / 2;
  return (
    <svg
      className="shrink-0"
      width={Math.max(width, 1) * COLUMN}
      height={ROW_HEIGHT}
      aria-hidden="true"
    >
      {row.edges.map((edge, index) => (
        <line
          key={index}
          x1={x(edge.from)}
          y1={edge.top ? 0 : half}
          x2={x(edge.to)}
          y2={edge.top ? half : ROW_HEIGHT}
          stroke={laneColor(edge.color)}
          strokeWidth="2"
        />
      ))}
      <circle
        cx={x(row.column)}
        cy={half}
        r="4"
        fill={laneColor(row.color)}
        stroke="var(--uf-color-bg)"
        strokeWidth="1.5"
      />
    </svg>
  );
}
