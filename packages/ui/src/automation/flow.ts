/**
 * Disposition du graphe des automatisations (plan 58) : des nœuds pour les
 * étapes, groupes, boucles, branches et parallèles, et les flèches d'ordre.
 * Calculée, jamais écrite dans le fichier.
 */

import type { StepDraft } from "./model";

export type FlowKind = "step" | "group" | "loop" | "branch" | "parallel" | "choice";

export interface FlowNode {
  /** Clé unique dans le graphe. */
  key: string;
  /** Étape du modèle à sélectionner ; absent pour un choix de branche. */
  step?: string;
  kind: FlowKind;
  label: string;
  /** Méthode, condition ou rang de la branche. */
  detail?: string;
  /** L'étape est aussi répétée par une boucle. */
  looping: boolean;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface FlowEdge {
  from: string;
  to: string;
}

export interface FlowLayout {
  nodes: FlowNode[];
  edges: FlowEdge[];
  width: number;
  height: number;
}

export const NODE_WIDTH = 190;
export const NODE_HEIGHT = 54;
const GAP_X = 30;
const GAP_Y = 14;

interface Block {
  nodes: FlowNode[];
  edges: FlowEdge[];
  width: number;
  height: number;
  entry: string | null;
  exits: string[];
}

const makeNode = (
  key: string,
  step: string | undefined,
  kind: FlowKind,
  label: string,
  detail: string | undefined,
  looping: boolean,
): FlowNode => ({
  key,
  step,
  kind,
  label,
  detail,
  looping,
  x: 0,
  y: 0,
  width: NODE_WIDTH,
  height: NODE_HEIGHT,
});

/** Décalage d'un bloc : tous ses nœuds et ses flèches restent cohérents. */
function shift(block: Block, dx: number, dy: number): Block {
  return {
    ...block,
    nodes: block.nodes.map((node) => ({ ...node, x: node.x + dx, y: node.y + dy })),
  };
}

function kindOf(step: StepDraft): FlowKind {
  if (step.branch) return "branch";
  if (step.parallel) return "parallel";
  if (step.group) return "group";
  if (step.loop) return "loop";
  return "step";
}

function methodOf(step: StepDraft): string | undefined {
  const method = step.http?.method ?? step.override?.method;
  if (typeof method === "string" && method) return method;
  if (step.request) return step.request;
  const form = ["graphql", "soap", "ws", "sse", "sio", "grpc", "mqtt", "mcp"] as const;
  const own = form.find((key) => step[key] !== undefined);
  return own;
}

function labels(branch: { when?: string; else?: boolean }): string {
  if (branch.else) return "else";
  return branch.when?.trim() || "…";
}

/** Bloc d'une étape : son nœud, puis celui de ses étapes internes. */
function stepBlock(step: StepDraft): Block {
  const kind = kindOf(step);
  const main = makeNode(step.id, step.id, kind, step.id, methodOf(step), step.loop !== undefined);
  if (step.group) {
    const inner = linear(step.group.steps ?? []);
    const at = shift(inner, NODE_WIDTH + GAP_X, NODE_HEIGHT + GAP_Y);
    return {
      nodes: [main, ...at.nodes],
      edges: [...(inner.entry ? [{ from: main.key, to: inner.entry }] : []), ...at.edges],
      width: NODE_WIDTH + GAP_X + inner.width,
      height: NODE_HEIGHT + GAP_Y + inner.height,
      entry: main.key,
      exits: inner.exits.length ? inner.exits : [main.key],
    };
  }
  if (step.branch) {
    return alternatives(main, step.branch, "branch");
  }
  if (step.parallel) {
    return alternatives(main, step.parallel, "parallel");
  }
  return {
    nodes: [main],
    edges: [],
    width: NODE_WIDTH,
    height: NODE_HEIGHT,
    entry: main.key,
    exits: [main.key],
  };
}

/**
 * Branches d'une étape : un nœud de choix par branche, chacun suivi de ses
 * étapes. Un embranchement les empile ; un parallèle les met côte à côte.
 */
function alternatives(
  main: FlowNode,
  branches: readonly { when?: string; else?: boolean; steps?: StepDraft[] }[],
  kind: "branch" | "parallel",
): Block {
  const nodes: FlowNode[] = [main];
  const edges: FlowEdge[] = [];
  const exits: string[] = [];
  let width = NODE_WIDTH;
  let height = NODE_HEIGHT;
  let cursor = NODE_HEIGHT + GAP_Y;
  let column = 0;
  for (const [at, branch] of branches.entries()) {
    const key = `${main.key}#${kind}${at}`;
    const choice = makeNode(key, undefined, "choice", labels(branch), undefined, false);
    const inner = linear(branch.steps ?? []);
    const holder: Block = {
      nodes: [choice, ...shift(inner, 0, NODE_HEIGHT + GAP_Y).nodes],
      edges: [...(inner.entry ? [{ from: key, to: inner.entry }] : []), ...inner.edges],
      width: Math.max(NODE_WIDTH, inner.width),
      height: NODE_HEIGHT + GAP_Y + inner.height,
      entry: key,
      exits: inner.exits.length ? inner.exits : [key],
    };
    const x = kind === "parallel" ? NODE_WIDTH + GAP_X + column : NODE_WIDTH + GAP_X;
    const y = kind === "parallel" ? NODE_HEIGHT + GAP_Y : cursor;
    const placed = shift(holder, x, y);
    nodes.push(...placed.nodes);
    edges.push({ from: main.key, to: key }, ...placed.edges);
    exits.push(...holder.exits);
    if (kind === "parallel") {
      column += holder.width + GAP_X;
      width = Math.max(width, x + holder.width);
      height = Math.max(height, y + holder.height);
    } else {
      cursor = y + holder.height + GAP_Y;
      width = Math.max(width, x + holder.width);
      height = cursor - GAP_Y;
    }
  }
  return { nodes, edges, width, height, entry: main.key, exits: exits.length ? exits : [main.key] };
}

/** Étapes à la suite : de haut en bas, reliées de la dernière à la suivante. */
function linear(steps: readonly StepDraft[]): Block {
  const nodes: FlowNode[] = [];
  const edges: FlowEdge[] = [];
  let y = 0;
  let width = 0;
  let entry: string | null = null;
  let exits: string[] = [];
  for (const step of steps) {
    const block = stepBlock(step);
    for (const from of exits) {
      if (block.entry) edges.push({ from, to: block.entry });
    }
    nodes.push(...block.nodes.map((node) => ({ ...node, y: node.y + y })));
    edges.push(...block.edges);
    width = Math.max(width, block.width);
    if (entry === null) entry = block.entry;
    exits = block.exits;
    y += block.height + GAP_Y;
  }
  return {
    nodes,
    edges,
    width: width || NODE_WIDTH,
    height: steps.length ? y - GAP_Y : 0,
    entry,
    exits,
  };
}

/** Disposition complète : tous les nœuds partent en haut à gauche. */
export function layoutFlow(steps: readonly StepDraft[]): FlowLayout {
  const block = linear(steps);
  return { nodes: block.nodes, edges: block.edges, width: block.width, height: block.height };
}
