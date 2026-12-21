import { For } from "solid-js";
import type { LaneRow } from "../bindings";

/** Hauteur d'une ligne d'historique et largeur d'une colonne du graphe (px). */
export const ROW_HEIGHT = 24;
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

export function laneColor(index: number): string {
  return `var(--uf-syntax-${PALETTE[index % PALETTE.length]})`;
}

const x = (column: number) => column * COLUMN + COLUMN / 2;

/** Graphe d'une ligne : segments calculés par le cœur, dessinés en SVG. */
export function GraphCell(props: { row: LaneRow; width: number }) {
  const half = ROW_HEIGHT / 2;
  return (
    <svg
      class="uf-git-graph"
      width={Math.max(props.width, 1) * COLUMN}
      height={ROW_HEIGHT}
      aria-hidden="true"
    >
      <For each={props.row.edges}>
        {(edge) => (
          <line
            x1={x(edge.from)}
            y1={edge.top ? 0 : half}
            x2={x(edge.to)}
            y2={edge.top ? half : ROW_HEIGHT}
            stroke={laneColor(edge.color)}
            stroke-width="2"
          />
        )}
      </For>
      <circle
        cx={x(props.row.column)}
        cy={half}
        r="4"
        fill={laneColor(props.row.color)}
        stroke="var(--uf-color-bg)"
        stroke-width="1.5"
      />
    </svg>
  );
}
