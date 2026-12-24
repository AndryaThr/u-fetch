import { useMemo } from "react";
import type { StepState, StepResult } from "../bindings";
import { useApp } from "../context";
import { Icon, type IconName } from "../icons";
import { useSignal } from "../reactive";
import { cn } from "../ui/cn";
import { Pane, PaneHeader, PaneTitle } from "../ui/pane";
import { layoutFlow, NODE_HEIGHT, type FlowNode } from "./flow";
import { flatten, type StepDraft } from "./model";
import { stateColor } from "./RunPane";
import type { AutomationRun } from "./runs";

const ICON: Record<FlowNode["kind"], IconName> = {
  step: "protocol.http",
  group: "automation.group",
  loop: "automation.loop",
  branch: "git.branch",
  parallel: "layout.columns",
  choice: "git.branch",
};

/**
 * Graphe d'une automatisation : les mêmes étapes que la liste, disposées
 * automatiquement, avec l'état de chaque nœud pendant l'exécution.
 */
export function FlowGraph({
  steps,
  selected,
  onSelect,
  run,
}: {
  steps: readonly StepDraft[];
  selected?: string;
  onSelect(step: string | undefined): void;
  run: AutomationRun;
}) {
  const { t } = useApp().i18n;
  const state = useSignal(run.state);
  const layout = useMemo(() => layoutFlow(steps), [steps]);
  const byKey = useMemo(() => new Map(layout.nodes.map((node) => [node.key, node])), [layout]);
  const byStep = useMemo(
    () => new Map(flatten(steps).map((placed) => [placed.step.id, placed.step])),
    [steps],
  );
  const results = useMemo(
    () => (state.running || state.results.length ? state.results : (state.past[0]?.steps ?? [])),
    [state.running, state.results, state.past],
  );
  const last = useMemo(() => {
    const found = new Map<string, StepResult>();
    for (const result of results) found.set(result.step, result);
    return found;
  }, [results]);

  /** État d'une étape : le sien, sinon celui de ses étapes internes. */
  const stateOf = (stepId: string): StepState | undefined => {
    const own = last.get(stepId);
    if (own) return own.state;
    const root = byStep.get(stepId);
    if (!root) return undefined;
    const inner = flatten([root])
      .slice(1)
      .flatMap((placed) => {
        const result = last.get(placed.step.id);
        return result ? [result] : [];
      });
    if (!inner.length) return undefined;
    if (inner.some((result) => result.state === "failed" || result.state === "timeout")) {
      return "failed";
    }
    if (inner.some((result) => result.state === "cancelled")) return "cancelled";
    return "passed";
  };

  const running = (stepId: string): boolean => {
    const current = state.running ? state.step?.id : undefined;
    if (!current) return false;
    if (current === stepId) return true;
    const root = byStep.get(stepId);
    return root !== undefined && flatten([root]).some((placed) => placed.step.id === current);
  };

  return (
    <Pane className="flex-1">
      <PaneHeader>
        <PaneTitle>{t("automation-graph")}</PaneTitle>
      </PaneHeader>
      {layout.nodes.length === 0 ? (
        <p className="p-3 text-fg-muted">{t("automation-graph-empty")}</p>
      ) : (
        <div className="min-h-0 flex-1 overflow-auto p-3">
          <div
            role="group"
            aria-label={t("automation-graph")}
            className="relative"
            style={{ width: layout.width + 4, height: layout.height + 4 }}
          >
            <svg
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 overflow-visible text-border"
              width={layout.width + 4}
              height={layout.height + 4}
            >
              {layout.edges.map((edge) => {
                const from = byKey.get(edge.from);
                const to = byKey.get(edge.to);
                if (!from || !to) return null;
                const x1 = from.x + from.width / 2;
                const y1 = from.y + from.height;
                const x2 = to.x + to.width / 2;
                const y2 = to.y;
                const middle = (y1 + y2) / 2;
                return (
                  <path
                    key={`${edge.from}->${edge.to}`}
                    d={`M ${x1} ${y1} C ${x1} ${middle}, ${x2} ${middle}, ${x2} ${y2}`}
                    fill="none"
                    stroke="currentColor"
                    strokeWidth={1.5}
                  />
                );
              })}
            </svg>
            {layout.nodes.map((node) => {
              const stepState = node.step ? stateOf(node.step) : undefined;
              const active = node.step ? running(node.step) : false;
              return (
                <button
                  key={node.key}
                  type="button"
                  aria-label={t("automation-graph-node", { step: node.label })}
                  aria-current={node.step !== undefined && node.step === selected}
                  className={cn(
                    "absolute flex cursor-pointer flex-col items-start justify-center gap-0.5 overflow-hidden rounded-md border border-border bg-bg px-2 text-left hover:bg-bg-hover",
                    node.step === selected && "border-accent ring-1 ring-accent",
                    active && "border-accent",
                    node.kind === "choice" && "border-dashed",
                  )}
                  style={{
                    left: node.x,
                    top: node.y,
                    width: node.width,
                    height: NODE_HEIGHT,
                  }}
                  onClick={() => (node.step ? onSelect(node.step) : undefined)}
                >
                  <span className="flex w-full items-center gap-1.5">
                    <Icon name={ICON[node.kind]} className="size-3.5 shrink-0 text-fg-muted" />
                    <span className="min-w-0 flex-1 truncate font-medium">{node.label}</span>
                    {node.looping && (
                      <Icon name="automation.loop" className="size-3.5 shrink-0 text-fg-muted" />
                    )}
                  </span>
                  <span className="flex w-full items-center gap-1.5 text-[0.8em] text-fg-muted">
                    {node.detail && <span className="min-w-0 truncate">{node.detail}</span>}
                    {active ? (
                      <span className="ml-auto shrink-0 text-accent">
                        {t("automation-sending", { attempt: state.step?.attempt ?? 1 })}
                      </span>
                    ) : (
                      stepState && (
                        <span className={cn("ml-auto shrink-0", stateColor(stepState))}>
                          {t(`automation-state-${stepState}`)}
                        </span>
                      )
                    )}
                  </span>
                </button>
              );
            })}
          </div>
          <p className="mt-3 text-fg-muted">{t("automation-graph-hint")}</p>
        </div>
      )}
    </Pane>
  );
}
