import { useEffect, useMemo, useState, type DragEvent, type KeyboardEvent } from "react";
import type { CoreError, IndexEntry, StepResult } from "../bindings";
import { useApp, useSecretType } from "../context";
import { EnvironmentSelect, ProtectedConfirm } from "../environments/EnvironmentSelect";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { RichText } from "../richtext/RichText";
import { useItemDraft } from "../request/useRequest";
import { isRequestKind, REQUEST_MIME } from "../tree/TreePane";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Dialog, DialogActions } from "../ui/dialog";
import { Empty } from "../ui/empty";
import { Input } from "../ui/field";
import { Menu, MenuItem } from "../ui/menu";
import { Method } from "../ui/method";
import { ErrorText } from "../ui/notice";
import { Pane, PaneHeader, PaneTitle } from "../ui/pane";
import { Panel, PanelGroup, PanelHandle } from "../ui/resizable";
import { CellCheck, CellInput, RowsTable } from "../ui/table";
import { NumberField, OnErrorField, TimingFields } from "./fields";
import { useLocal } from "../ui/local";
import {
  compact,
  copyStep,
  flatten,
  insertStep,
  moveStep,
  removeStep,
  renameStep,
  replaceStep,
  uniqueId,
  withFields,
  type AutomationDraft,
  type ExtractorDraft,
  type InputDraft,
  type StepDraft,
} from "./model";
import { Countdown, RunPane, stateColor, useDuration, useIteration } from "./RunPane";
import type { AutomationRun, RunOptions } from "./runs";
import { OutputsFields } from "./CollectFields";
import { FlowGraph } from "./FlowGraph";
import { StepEditor } from "./StepEditor";
import { TemplateText } from "../variables/TemplateText";

const STEP_MIME = "application/x-ufetch-step";
/** Noms de sortie réservés par le cœur (`steps.<id>.status`…). */
const RESERVED = ["status", "durationMs", "headers", "body", "page", "collected", "iterations"];

/** Automatisation : étapes à gauche, étape choisie et exécution à droite. */
export function AutomationView({
  collectionId,
  automationId,
}: {
  collectionId: string;
  automationId: string;
}) {
  const { i18n, transport, trees, automations, environments, settings } = useApp();
  const { t } = i18n;
  const { draft, edit, save, saveState, saveError, loadError, missing } =
    useItemDraft<AutomationDraft>(collectionId, automationId);
  const entries = useSignal(trees.get(collectionId).entries);
  const run = automations.get(collectionId, automationId);
  const state = useSignal(run.state);
  const environment = useSignal(environments.get(collectionId).state)?.environments.find(
    (env) => env.active,
  );
  /** Étape choisie ; aucune : réglages de l'automatisation. */
  const [selected, setSelected] = useState<string>();
  const [inputs, setInputs] = useState<Record<string, string>>({});
  const [picking, setPicking] = useState(false);
  const [confirming, setConfirming] = useState<RunOptions>();
  const [error, setError] = useState<CoreError>();
  const [problem, setProblem] = useState<CoreError>();
  /** Liste ou graphe : les deux édient le même brouillon. */
  const [view, setView] = useState<"list" | "graph">("list");

  useEffect(() => void run.load().catch(() => {}), [run]);

  // Références, extracteurs et expressions vérifiés par le cœur pendant la frappe.
  useEffect(() => {
    if (!draft) return;
    let live = true;
    const timer = setTimeout(() => {
      transport.automationCheck(draft as never).then(
        () => live && setProblem(undefined),
        (reason: CoreError) => live && setProblem(reason),
      );
    }, 300);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [transport, draft]);

  if (!draft) {
    return (
      <Pane className="flex-1">
        {loadError || missing ? (
          <Empty
            illustration="load-error"
            text={loadError ? i18n.error(loadError) : t("automation-missing")}
          />
        ) : (
          <p role="status" className="p-4 text-fg-muted">
            {t("request-loading")}
          </p>
        )}
      </Pane>
    );
  }

  const steps = draft.steps ?? [];
  const placed = flatten(steps);
  const chosen = placed.find((p) => p.step.id === selected);
  const step = chosen?.step;
  const setSteps = (change: (steps: StepDraft[]) => StepDraft[]) =>
    edit((d) => ({ ...d, steps: change(d.steps ?? []) }));
  /** Sans place donnée : à la fin du groupe choisi, sinon de l'automatisation. */
  const insert = (added: StepDraft, place?: Place) => {
    const parent = place ? place.parent : step?.group ? step.id : chosen?.parent;
    setSteps((list) => insertStep(list, added, parent, place?.at ?? Infinity));
    setSelected(added.id);
  };
  const ids = placed.map((p) => p.step.id);
  const addRequest = (entry: IndexEntry, place?: Place) =>
    insert({ id: uniqueId(entry.name, ids, "step"), request: entry.id }, place);
  const rename = (from: string, to: string) => {
    if (ids.includes(to)) {
      setError({ code: "automation-step-duplicate", args: { step: to } });
      return;
    }
    setError(undefined);
    edit((d) => renameStep(d, from, to));
    setSelected(to);
  };

  const start = (options: RunOptions) => {
    setConfirming(undefined);
    setError(undefined);
    run.start(draft, { ...options, inputs });
  };
  const tryStart = (options: RunOptions = {}) => {
    if (state.running) return;
    const ask = settings.get<boolean>("general.confirmations.sendProtected") !== false;
    if (environment?.protected && ask) setConfirming(options);
    else start(options);
  };
  const extract = (wanted: string, extractor: ExtractorDraft) => {
    if (!step) return;
    const taken = [...RESERVED, ...Object.keys(step.extract ?? {})];
    const name = uniqueId(wanted, taken, "value");
    const next = { ...step, extract: { ...step.extract, [name]: extractor } };
    setSteps((list) => replaceStep(list, step.id, next));
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (!e.ctrlKey || !e.currentTarget.contains(e.target as Node)) return;
    if (e.key === "Enter") tryStart();
    else if (e.key.toLowerCase() === "s") void save();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col" onKeyDownCapture={onKeyDown}>
      <Pane className="shrink-0 gap-2 border-b border-border p-3">
        <div className="flex flex-wrap items-center gap-2">
          <h1 className="min-w-0 truncate font-semibold">{draft.name}</h1>
          <span
            role="status"
            className={cn("flex-1 text-fg-muted", saveState === "error" && "text-danger")}
          >
            {t(
              saveState === "saved"
                ? "request-saved"
                : saveState === "error"
                  ? "request-save-error"
                  : "request-saving",
            )}
          </span>
          <div role="group" aria-label={t("automation-view")} className="flex items-center">
            <Button
              variant="ghost"
              size="icon"
              aria-label={t("automation-view-list")}
              title={t("automation-view-list")}
              aria-pressed={view === "list"}
              onClick={() => setView("list")}
            >
              <Icon name="layout.stacked" />
            </Button>
            <Button
              variant="ghost"
              size="icon"
              aria-label={t("automation-view-graph")}
              title={t("automation-view-graph")}
              aria-pressed={view === "graph"}
              onClick={() => setView("graph")}
            >
              <Icon name="layout.columns" />
            </Button>
          </div>
          <EnvironmentSelect collectionId={collectionId} onError={setError} />
          <RunControls run={run} disabled={steps.length === 0} onStart={tryStart} />
        </div>
        {!!draft.inputs?.length && (
          <InputValues inputs={draft.inputs} values={inputs} onChange={setInputs} />
        )}
        <ErrorText error={[saveError, error]} />
        {problem && steps.length > 0 && (
          <p role="status" className="flex items-center gap-1.5 text-warning">
            <Icon name="status.error" />
            {i18n.error(problem)}
          </p>
        )}
      </Pane>

      <PanelGroup orientation="horizontal" className="min-h-0 flex-1">
        <Panel
          id="steps"
          className="flex"
          defaultSize={260}
          minSize={180}
          groupResizeBehavior="preserve-pixel-size"
        >
          {view === "graph" ? (
            <FlowGraph steps={steps} selected={step?.id} onSelect={setSelected} run={run} />
          ) : (
            <StepList
              steps={steps}
              entries={entries}
              run={run}
              selected={step?.id}
              onSelect={setSelected}
              onChange={setSteps}
              onDropRequest={(id, place) => {
                const entry = entries.find((e) => e.id === id);
                if (entry) addRequest(entry, place);
              }}
              onPick={() => setPicking(true)}
              onNew={() =>
                insert({
                  id: uniqueId(t("automation-step"), ids, "step"),
                  http: { method: "GET", url: "" },
                })
              }
              onNewSession={() =>
                insert({
                  id: uniqueId(t("automation-connection"), ids, "session"),
                  ws: { url: "" },
                  actions: [],
                })
              }
              onNewGroup={() =>
                insert({ id: uniqueId(t("automation-group"), ids, "group"), group: { steps: [] } })
              }
              onNewBranch={() =>
                insert({
                  id: uniqueId(t("automation-branch"), ids, "branch"),
                  branch: [
                    { when: "", steps: [] },
                    { else: true, steps: [] },
                  ],
                })
              }
              onNewParallel={() =>
                insert({
                  id: uniqueId(t("automation-parallel"), ids, "parallel"),
                  parallel: [{ steps: [] }, { steps: [] }],
                })
              }
              onRunFrom={(fromStep) => tryStart({ fromStep })}
            />
          )}
        </Panel>
        <PanelHandle orientation="horizontal" aria-label={t("automation-steps-resize")} />
        <Panel id="editor" minSize={320} className="flex">
          <PanelGroup orientation="vertical" className="min-h-0 flex-1">
            <Panel id="step" minSize={140} className="flex">
              <Pane className="flex-1">
                {step ? (
                  <StepEditor
                    // L'étape renommée garde son éditeur ; une autre étape en a un neuf.
                    key={`${step.request ?? (step.group ? "group" : step.branch ? "branch" : step.parallel ? "parallel" : "http")}:${ids.indexOf(step.id)}:${ids.length}`}
                    collectionId={collectionId}
                    automation={draft}
                    step={step}
                    entry={entries.find((e) => e.id === step.request)}
                    onChange={(next) => setSteps((list) => replaceStep(list, step.id, next))}
                    onRename={(id) => rename(step.id, id)}
                    onSelect={setSelected}
                  />
                ) : (
                  <AutomationSettings
                    collectionId={collectionId}
                    draft={draft}
                    onChange={(patch) => edit((d) => withFields(d, patch))}
                  />
                )}
              </Pane>
            </Panel>
            <PanelHandle orientation="vertical" aria-label={t("automation-run-resize")} />
            <Panel
              id="run"
              className="flex"
              defaultSize={260}
              minSize={120}
              groupResizeBehavior="preserve-pixel-size"
            >
              <Pane className="flex-1">
                <RunPane
                  collectionId={collectionId}
                  automationId={automationId}
                  run={run}
                  selected={step?.id}
                  onSelect={setSelected}
                  onExtract={extract}
                />
              </Pane>
            </Panel>
          </PanelGroup>
        </Panel>
      </PanelGroup>

      {picking && (
        <RequestPicker
          requests={entries.filter((e) => isRequestKind(e.kind))}
          onPick={(entry) => {
            setPicking(false);
            addRequest(entry);
          }}
          onClose={() => setPicking(false)}
        />
      )}
      {confirming && (
        <ProtectedConfirm
          environment={environment?.name ?? ""}
          onConfirm={() => start(confirming)}
          onClose={() => setConfirming(undefined)}
        />
      )}
    </div>
  );
}

function RunControls({
  run,
  disabled,
  onStart,
}: {
  run: AutomationRun;
  disabled: boolean;
  onStart(options?: RunOptions): void;
}) {
  const { t } = useApp().i18n;
  const { running, pausing, paused, resumable } = useSignal(run.state);
  if (!running) {
    return (
      <>
        {resumable && (
          <Button
            disabled={disabled}
            title={t("automation-resume-hint", { step: resumable.step })}
            onClick={() => onStart({ resume: true })}
          >
            <Icon name="action.run" />
            {t("automation-resume-page", { page: resumable.pages + 1 })}
          </Button>
        )}
        <Button disabled={disabled} onClick={() => onStart({ stepByStep: true })}>
          <Icon name="action.step" />
          {t("automation-step-by-step")}
        </Button>
        <Button
          variant="primary"
          disabled={disabled}
          title={t("automation-start-shortcut")}
          onClick={() => onStart()}
        >
          <Icon name="action.run" />
          {t("automation-start")}
        </Button>
      </>
    );
  }
  return (
    <>
      {pausing ? (
        <>
          <Button disabled={!paused} onClick={() => run.control("step")}>
            <Icon name="action.step" />
            {t("automation-next")}
          </Button>
          <Button onClick={() => run.control("resume")}>
            <Icon name="action.run" />
            {t("automation-resume")}
          </Button>
        </>
      ) : (
        <Button onClick={() => run.control("pause")}>
          <Icon name="action.pause" />
          {t("automation-pause")}
        </Button>
      )}
      <Button onClick={() => run.control("stop")}>
        <Icon name="action.stop" />
        {t("automation-stop")}
      </Button>
    </>
  );
}

/** Valeurs des entrées pour la prochaine exécution, jamais enregistrées. */
function InputValues({
  inputs,
  values,
  onChange,
}: {
  inputs: readonly InputDraft[];
  values: Record<string, string>;
  onChange(values: Record<string, string>): void;
}) {
  const secretType = useSecretType();
  return (
    <div className="flex flex-wrap gap-x-4 gap-y-2">
      {inputs
        .filter((input) => input.name)
        .map(({ name, description, default: fallback, secret }) => (
          <label key={name} className="flex items-center gap-2" title={description}>
            <span className="text-fg-muted">{name}</span>
            <Input
              type={secret ? secretType : "text"}
              className="w-44"
              placeholder={secret ? undefined : fallback}
              value={values[name] ?? ""}
              onChange={(e) => {
                const { [name]: _, ...rest } = values;
                // Vide : la valeur par défaut s'applique.
                onChange(e.target.value ? { ...rest, [name]: e.target.value } : rest);
              }}
            />
          </label>
        ))}
    </div>
  );
}

/** Place d'un dépôt : groupe (`undefined` : premier niveau) et rang. */
interface Place {
  parent?: string;
  at: number;
}

const samePlace = (a: Place | undefined, b: Place) => a?.parent === b.parent && a?.at === b.at;

/** Étapes dans l'ordre : dépôt depuis l'arbre, déplacées à la souris ou par Alt+flèches. */
function StepList({
  steps,
  entries,
  run,
  selected,
  onSelect,
  onChange,
  onDropRequest,
  onPick,
  onNew,
  onNewGroup,
  onNewBranch,
  onNewParallel,
  onNewSession,
  onRunFrom,
}: {
  steps: readonly StepDraft[];
  entries: readonly IndexEntry[];
  run: AutomationRun;
  selected?: string;
  onSelect(step: string | undefined): void;
  onChange(change: (steps: StepDraft[]) => StepDraft[]): void;
  onDropRequest(id: string, place: Place): void;
  onPick(): void;
  onNew(): void;
  onNewGroup(): void;
  onNewBranch(): void;
  onNewParallel(): void;
  onNewSession(): void;
  onRunFrom(step: string): void;
}) {
  const { t } = useApp().i18n;
  const state = useSignal(run.state);
  const duration = useDuration();
  const iteration = useIteration();
  /** Où le dépôt en cours insérerait. */
  const [target, setTarget] = useState<Place>();
  const byId = new Map(entries.map((entry) => [entry.id, entry]));
  const results = state.running || state.results.length ? state.results : state.past[0]?.steps;
  const last = useMemo(() => {
    const found = new Map<string, StepResult>();
    for (const result of results ?? []) found.set(result.step, result);
    return found;
  }, [results]);

  const move = (step: string, { parent, at }: Place) =>
    onChange((list) => moveStep(list, step, parent, at));
  const accepts = (e: DragEvent) =>
    e.dataTransfer.types.some((type) => type === REQUEST_MIME || type === STEP_MIME);
  const over = (place: Place) => (e: DragEvent) => {
    if (!accepts(e)) return;
    e.preventDefault();
    e.stopPropagation();
    e.dataTransfer.dropEffect = e.dataTransfer.types.includes(STEP_MIME) ? "move" : "copy";
    setTarget(place);
  };
  const drop = (place: Place) => (e: DragEvent) => {
    if (!accepts(e)) return;
    e.preventDefault();
    e.stopPropagation();
    setTarget(undefined);
    const step = e.dataTransfer.getData(STEP_MIME);
    if (step) move(step, place);
    else onDropRequest(e.dataTransfer.getData(REQUEST_MIME), place);
  };

  /** Progression d'une étape en cours, sinon son dernier résultat. */
  const status = (step: StepDraft) => {
    const now = state.running && state.step?.id === step.id ? state.step : undefined;
    const pass = state.iterations[`${step.id}#page`] ?? state.iterations[step.id];
    const result = last.get(step.id);
    if (now || pass) {
      return (
        <span className="truncate text-[0.85em] text-accent">
          {pass && iteration(pass)}
          {pass && now && " · "}
          {now &&
            (state.waiting ? (
              <Countdown waiting={state.waiting} />
            ) : (
              t(state.paused ? "automation-paused" : "automation-sending", {
                attempt: now.attempt,
              })
            ))}
        </span>
      );
    }
    if (!result) return null;
    return (
      <span className={cn("truncate text-[0.85em]", stateColor(result.state))}>
        {[
          t(`automation-state-${result.state}`),
          result.summary &&
            t(result.summary.pages ? "automation-pages" : "automation-iterations", {
              count: result.summary.iterations,
            }),
          duration(result.durationMs),
        ]
          .filter(Boolean)
          .join(" · ")}
      </span>
    );
  };

  /** Étapes d'un niveau ; `up` : place du groupe qui les contient. */
  const level = (siblings: readonly StepDraft[], parent?: string, up?: Place) =>
    siblings.map((step, index) => {
      const entry = step.request ? byId.get(step.request) : undefined;
      const method = String(step.http?.method ?? step.override?.method ?? entry?.method ?? "");
      const end = siblings.length;
      const before = siblings[index - 1];
      const enter = before?.group && {
        parent: before.id,
        at: before.group.steps?.length ?? 0,
      };
      const leave = up && { parent: up.parent, at: up.at + 1 };
      const inner = step.group?.steps ?? [];
      // Une flèche vers le haut ou le bas sort du groupe à ses extrémités.
      const higher = index > 0 ? { parent, at: index - 1 } : up;
      const lower = index < end - 1 ? { parent, at: index + 2 } : leave;
      const keys: Record<string, Place | undefined> = {
        ArrowUp: higher,
        ArrowDown: lower,
        ArrowRight: enter,
        ArrowLeft: leave,
      };
      return (
        <li
          key={step.id}
          onDragOver={over({ parent, at: index })}
          onDrop={drop({ parent, at: index })}
        >
          <div
            className={cn(
              "group relative flex items-center rounded-md pr-1 hover:bg-bg-hover",
              step.id === selected && "bg-bg-selected hover:bg-bg-selected",
              samePlace(target, { parent, at: index }) && "border-t-2 border-accent",
              index === end - 1 &&
                samePlace(target, { parent, at: end }) &&
                "border-b-2 border-accent",
            )}
            draggable
            onDragStart={(e) => {
              e.dataTransfer.effectAllowed = "move";
              e.dataTransfer.setData(STEP_MIME, step.id);
            }}
            onDragEnd={() => setTarget(undefined)}
          >
            <button
              type="button"
              aria-current={step.id === selected}
              title={entry?.name ?? step.id}
              className="flex min-h-row min-w-0 flex-1 cursor-pointer items-center gap-2 rounded-md px-2 py-1 text-left"
              onClick={() => onSelect(step.id)}
              onKeyDown={(e) => {
                if (!e.altKey || !(e.key in keys)) return;
                e.preventDefault();
                const place = keys[e.key];
                if (place) move(step.id, place);
              }}
            >
              <span className="w-4 shrink-0 text-right text-fg-muted">{index + 1}</span>
              {step.branch || step.parallel ? (
                <span className="flex w-10 shrink-0 text-fg-muted">
                  <Icon name={step.branch ? "git.branch" : "layout.columns"} className="size-4" />
                </span>
              ) : step.group ? (
                <span className="flex w-10 shrink-0 text-fg-muted">
                  <Icon name="automation.group" className="size-4" />
                </span>
              ) : (
                <Method method={method} />
              )}
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="flex items-center gap-1.5">
                  <span className="truncate">{step.id}</span>
                  {step.loop && (
                    <Icon name="automation.loop" className="size-3.5 shrink-0 text-fg-muted" />
                  )}
                </span>
                {status(step)}
              </span>
            </button>
            <Menu
              trigger={
                <button
                  type="button"
                  aria-label={t("automation-step-actions", { step: step.id })}
                  className="flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-sm text-fg-muted opacity-0 group-hover:opacity-100 hover:text-fg focus-visible:opacity-100 data-[state=open]:opacity-100"
                >
                  <Icon name="action.more" className="size-3.5" />
                </button>
              }
            >
              {parent === undefined && (
                <MenuItem disabled={state.running} onSelect={() => onRunFrom(step.id)}>
                  <Icon name="action.run" />
                  {t("automation-run-from")}
                </MenuItem>
              )}
              <MenuItem disabled={!higher} onSelect={() => higher && move(step.id, higher)}>
                <Icon name="action.up" />
                {t("runner-move-up")}
              </MenuItem>
              <MenuItem disabled={!lower} onSelect={() => lower && move(step.id, lower)}>
                <Icon name="action.down" />
                {t("runner-move-down")}
              </MenuItem>
              {enter && (
                <MenuItem onSelect={() => move(step.id, enter)}>
                  <Icon name="automation.group" />
                  {t("automation-group-enter")}
                </MenuItem>
              )}
              {leave && (
                <MenuItem onSelect={() => move(step.id, leave)}>
                  <Icon name="automation.group" />
                  {t("automation-group-leave")}
                </MenuItem>
              )}
              <MenuItem
                onSelect={() => {
                  const taken = flatten(steps).map((p) => p.step.id);
                  const copy = copyStep(step, taken);
                  onChange((list) => insertStep(list, copy, parent, index + 1));
                  onSelect(copy.id);
                }}
              >
                <Icon name="action.duplicate" />
                {t("tree-duplicate")}
              </MenuItem>
              <MenuItem
                className="text-danger"
                onSelect={() => {
                  onChange((list) => removeStep(list, step.id));
                  const removed = flatten([step]).some((p) => p.step.id === selected);
                  if (removed) onSelect((siblings[index + 1] ?? before)?.id ?? parent);
                }}
              >
                <Icon name="action.delete" />
                {t("automation-remove")}
              </MenuItem>
            </Menu>
          </div>
          {step.group && (
            <div
              className={cn(
                "ml-4 border-l border-border pb-1.5 pl-1",
                samePlace(target, { parent: step.id, at: inner.length }) && "border-accent",
              )}
              onDragOver={over({ parent: step.id, at: inner.length })}
              onDrop={drop({ parent: step.id, at: inner.length })}
            >
              {inner.length === 0 ? (
                <p className="px-2 py-1 text-fg-muted">{t("automation-group-empty")}</p>
              ) : (
                <ol aria-label={step.id}>{level(inner, step.id, { parent, at: index })}</ol>
              )}
            </div>
          )}
        </li>
      );
    });

  return (
    <Pane
      className="flex-1"
      onDragOver={over({ at: steps.length })}
      onDrop={drop({ at: steps.length })}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setTarget(undefined);
      }}
    >
      <PaneHeader>
        <PaneTitle>{t("automation-steps")}</PaneTitle>
        <Menu
          trigger={
            <Button
              variant="ghost"
              size="icon"
              aria-label={t("automation-add")}
              title={t("automation-add")}
            >
              <Icon name="action.new" />
            </Button>
          }
        >
          {/* Après la fermeture du menu, qui rend le focus à son bouton. */}
          <MenuItem onSelect={() => setTimeout(onPick)}>
            <Icon name="collection.open" />
            {t("automation-add-request")}
          </MenuItem>
          <MenuItem onSelect={onNew}>
            <Icon name="protocol.http" />
            {t("automation-add-http")}
          </MenuItem>
          <MenuItem onSelect={onNewSession}>
            <Icon name="protocol.ws" />
            {t("automation-add-session")}
          </MenuItem>
          <MenuItem onSelect={onNewGroup}>
            <Icon name="automation.group" />
            {t("automation-add-group")}
          </MenuItem>
          <MenuItem onSelect={onNewBranch}>
            <Icon name="git.branch" />
            {t("automation-add-branch")}
          </MenuItem>
          <MenuItem onSelect={onNewParallel}>
            <Icon name="layout.columns" />
            {t("automation-add-parallel")}
          </MenuItem>
        </Menu>
      </PaneHeader>
      <div className="min-h-0 flex-1 overflow-auto p-1.5">
        <button
          type="button"
          aria-current={!selected}
          className="flex h-row w-full cursor-pointer items-center gap-2 rounded-md px-2 text-left hover:bg-bg-hover aria-[current=true]:bg-bg-selected"
          onClick={() => onSelect(undefined)}
        >
          <Icon name="app.settings" className="text-fg-muted" />
          {t("automation-settings")}
        </button>
        <hr className="my-1.5 border-border" />
        {steps.length === 0 && <p className="p-2 text-fg-muted">{t("automation-steps-empty")}</p>}
        <ol aria-label={t("automation-steps")}>{level(steps)}</ol>
      </div>
    </Pane>
  );
}

function RequestPicker({
  requests,
  onPick,
  onClose,
}: {
  requests: readonly IndexEntry[];
  onPick(entry: IndexEntry): void;
  onClose(): void;
}) {
  const { t } = useApp().i18n;
  const [query, setQuery] = useState("");
  const wanted = query.trim().toLowerCase();
  const shown = requests.filter((e) => `${e.name} ${e.url ?? ""}`.toLowerCase().includes(wanted));
  return (
    <Dialog title={t("automation-add-request")} onClose={onClose}>
      <Input
        type="search"
        aria-label={t("tree-filter")}
        placeholder={t("tree-filter")}
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && shown[0]) onPick(shown[0]);
        }}
      />
      {shown.length === 0 && <p className="text-fg-muted">{t("search-empty")}</p>}
      <ul className="min-h-0 overflow-auto">
        {shown.map((entry) => (
          <li key={entry.id}>
            <button
              type="button"
              className="flex h-row w-full cursor-pointer items-center gap-2 rounded-md px-2 text-left hover:bg-bg-hover"
              onClick={() => onPick(entry)}
            >
              <Method method={entry.method ?? "POST"} />
              <span className="truncate">{entry.name}</span>
              <span className="min-w-0 flex-1 truncate text-fg-muted">
                <TemplateText text={entry.url ?? ""} />
              </span>
            </button>
          </li>
        ))}
      </ul>
      <DialogActions>
        <Button onClick={onClose}>{t("collection-cancel")}</Button>
      </DialogActions>
    </Dialog>
  );
}

const inputsOf = (rows: readonly InputDraft[]) => {
  const named = rows.flatMap((row) => (row.name.trim() ? [compact(row) as InputDraft] : []));
  return named.length ? named : undefined;
};

/** Réglages communs : entrées, rythme et erreurs par défaut, durée maximale. */
function AutomationSettings({
  collectionId,
  draft,
  onChange,
}: {
  collectionId: string;
  draft: AutomationDraft;
  onChange(patch: Partial<AutomationDraft>): void;
}) {
  const { t } = useApp().i18n;
  const [inputs, setInputs] = useLocal(draft.inputs, (list): InputDraft[] => list ?? [], inputsOf);
  const collected = flatten(draft.steps ?? [])
    .filter((p) => p.step.collect)
    .at(-1)?.step.id;
  const setDefaults = (patch: Partial<NonNullable<AutomationDraft["defaults"]>>) =>
    onChange({ defaults: compact({ ...draft.defaults, ...patch }) });
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-6 overflow-auto p-3">
      <section className="flex max-w-3xl flex-col gap-2">
        <h2 className="font-semibold">{t("description-title")}</h2>
        <RichText
          label={t("description-title")}
          add={t("description-add")}
          collectionId={collectionId}
          value={draft.docs ?? ""}
          onChange={(docs) => onChange({ docs: docs.trim() ? docs : undefined })}
        />
      </section>
      <section className="flex flex-col gap-2">
        <h2 className="font-semibold">{t("automation-inputs")}</h2>
        <p className="text-fg-muted">{t("automation-inputs-hint")}</p>
        <RowsTable<InputDraft>
          label={t("automation-inputs")}
          columns={[
            "request-kv-name",
            "automation-extract-default",
            "request-kv-description",
            "automation-extract-secret",
          ]}
          rows={inputs}
          blank={{ name: "" }}
          onChange={(rows) => {
            setInputs(rows);
            onChange({ inputs: inputsOf(rows) });
          }}
        >
          {(row, update) => (
            <>
              {(
                [
                  ["name", "request-kv-name"],
                  ["default", "automation-extract-default"],
                  ["description", "request-kv-description"],
                ] as const
              ).map(([key, label]) => (
                <td key={key}>
                  <CellInput
                    aria-label={t(label)}
                    value={row[key] ?? ""}
                    onChange={(e) => update({ [key]: e.target.value })}
                  />
                </td>
              ))}
              <CellCheck
                label={t("automation-extract-secret")}
                checked={row.secret === true}
                onChange={(e) => update({ secret: e.target.checked || undefined })}
              />
            </>
          )}
        </RowsTable>
      </section>
      <section className="flex max-w-2xl flex-col gap-2">
        <h2 className="font-semibold">{t("automation-defaults")}</h2>
        <TimingFields value={draft.defaults ?? {}} onChange={setDefaults} />
        <OnErrorField
          value={draft.defaults?.onError}
          onChange={(onError) => setDefaults({ onError })}
        />
        <NumberField
          label={t("automation-max-duration")}
          placeholder={t("automation-none")}
          value={draft.maxDurationMs}
          onChange={(maxDurationMs) => onChange({ maxDurationMs })}
        />
      </section>
      <OutputsFields
        collectionId={collectionId}
        hint={t("automation-outputs-hint")}
        outputs={draft.outputs}
        suggested={collected ? `steps.${collected}.collected` : "all"}
        paged={false}
        onChange={(outputs) => onChange({ outputs })}
      />
    </div>
  );
}
