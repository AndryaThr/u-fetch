import { useEffect, useId, useState } from "react";
import type { ReactNode } from "react";
import type { CoreError, EntryKind, IndexEntry } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { CodeEditor } from "../request/CodeEditor";
import { RequestBar, RequestTabs } from "../request/RequestEditor";
import { isGraphql, isSoap, type AnyRequestDraft, type RequestDraft } from "../request/model";
import { UrlVariables } from "../request/UrlVariables";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Empty } from "../ui/empty";
import { Field, Input, Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import {
  cellInput,
  DelayField,
  NumberField,
  OnErrorField,
  RowsTable,
  StatusesField,
  TimingFields,
  useLocal,
} from "./fields";
import { CollectFields } from "./CollectFields";
import { LoopFields } from "./LoopFields";
import {
  compact,
  diffRequest,
  EXTRACT_FROM,
  flatten,
  formatDelay,
  inlineOf,
  ownForm,
  requestOf,
  uniqueId,
  withFields,
  type AutomationDraft,
  type BranchDraft,
  type ParallelBranchDraft,
  type ExtractFrom,
  type ExtractorDraft,
  type RetryDraft,
  type StepDraft,
} from "./model";

/** Fichier de l'étape : sa requête, sinon un fichier fictif à la racine (comme le cœur). */
const pathOf = (step: StepDraft, entry: IndexEntry | undefined) =>
  entry?.path ?? `collection/${step.id}${step.graphql ? ".gql" : ".req"}.yaml`;

interface StepEditorProps {
  collectionId: string;
  automation: AutomationDraft;
  step: StepDraft;
  /** Requête référencée, si elle existe encore. */
  entry?: IndexEntry;
  onChange(step: StepDraft): void;
  onRename(id: string): void;
  /** Sélectionne une autre étape, par exemple une étape imbriquée dans une branche. */
  onSelect?(id: string | undefined): void;
}

/** Étape : un groupe, des branches, un parallèle, ou une requête. */
export function StepEditor(props: StepEditorProps) {
  const { step, entry } = props;
  if (step.group) return <GroupEditor {...props} />;
  if (step.branch) return <BranchEditor {...props} />;
  if (step.parallel) return <ParallelEditor {...props} />;
  const session =
    SESSIONS.some((kind) => step[kind]) ||
    (entry && (SESSIONS as readonly EntryKind[]).includes(entry.kind)) ||
    !hasForm(step);
  return session ? <SessionStep {...props} /> : <RequestStep {...props} />;
}

const SESSIONS = ["ws", "sse", "sio", "grpc", "mqtt", "mcp"] as const;
const hasForm = (step: StepDraft) => step.request !== undefined || ownForm(step) !== undefined;

/** Étape sur une connexion temps réel : son nom, puis ses actions en JSON (plan 41). */
function SessionStep({
  collectionId,
  automation,
  step,
  entry,
  onChange,
  onRename,
}: StepEditorProps) {
  const { t } = useApp().i18n;
  const patch = (fields: Partial<StepDraft>) => onChange(withFields(step, fields));
  const { ws, sse, sio, grpc, mqtt, mcp, override, actions = [] } = step;
  const [text, setText] = useState(() =>
    JSON.stringify({ ws, sse, sio, grpc, mqtt, mcp, override, actions }, null, 2),
  );
  const invalid = parseSession(text) === undefined;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 flex-col gap-2 p-3">
        <div className="flex flex-wrap items-center gap-2">
          <StepId key={step.id} id={step.id} onRename={onRename} />
          <span className="min-w-0 flex-1 truncate text-fg-muted">{entry?.name}</span>
        </div>
        <Field label={t("automation-connection")}>
          <Input
            placeholder={t("automation-none")}
            value={step.connection ?? ""}
            onChange={(e) => patch({ connection: e.target.value || undefined })}
          />
        </Field>
        <p className="text-fg-muted">{t("automation-connection-hint")}</p>
      </div>
      <Tabs defaultValue="actions">
        <TabsList aria-label={t("automation-tab-actions")} className="border-b border-border px-1">
          <TabsTrigger value="actions">{t("automation-tab-actions")}</TabsTrigger>
          <TabsTrigger value="extract">{t("automation-tab-extract")}</TabsTrigger>
          <TabsTrigger value="loop">{t("automation-tab-loop")}</TabsTrigger>
          <TabsTrigger value="collect">{t("automation-tab-collect")}</TabsTrigger>
          <TabsTrigger value="timing">{t("automation-tab-timing")}</TabsTrigger>
          <TabsTrigger value="errors">{t("automation-tab-errors")}</TabsTrigger>
        </TabsList>
        <TabsContent value="actions" className="flex flex-col">
          <p className={cn("px-3 py-2 text-fg-muted", invalid && "text-danger")}>
            {t(invalid ? "automation-actions-invalid" : "automation-actions-hint")}
          </p>
          <div className="min-h-0 flex-1">
            <CodeEditor
              label={t("automation-tab-actions")}
              language="json"
              value={text}
              onChange={(next) => {
                setText(next);
                const parsed = parseSession(next);
                if (parsed) {
                  const none = Object.fromEntries(SESSION_KEYS.map((key) => [key, undefined]));
                  patch({ ...none, ...parsed });
                }
              }}
            />
          </div>
        </TabsContent>
        <TabsContent value="extract">
          <ExtractTab step={step} patch={patch} />
        </TabsContent>
        <TabsContent value="loop">
          <LoopFields step={step} patch={patch} />
        </TabsContent>
        <TabsContent value="collect">
          <CollectFields collectionId={collectionId} step={step} patch={patch} />
        </TabsContent>
        <TabsContent value="timing">
          <div className="flex max-w-2xl flex-col gap-2 p-3">
            <DelayBefore step={step} patch={patch} />
            <TimingFields value={step} defaults={automation.defaults} onChange={patch} />
          </div>
        </TabsContent>
        <TabsContent value="errors">
          <div className="flex max-w-2xl flex-col gap-2 p-3">
            <FlowFields automation={automation} step={step} patch={patch} />
          </div>
        </TabsContent>
      </Tabs>
    </div>
  );
}

const SESSION_KEYS = [...SESSIONS, "override", "actions"] as const;

/** Clés de session d'un texte JSON ; `undefined` s'il est incomplet ou inconnu. */
function parseSession(text: string) {
  try {
    const value = JSON.parse(text) as StepDraft | null;
    if (typeof value !== "object" || value === null) return undefined;
    const known = Object.keys(value).every((key) =>
      (SESSION_KEYS as readonly string[]).includes(key),
    );
    return known && Array.isArray(value.actions ?? []) ? value : undefined;
  } catch {
    return undefined;
  }
}

/** Groupe : sa boucle, son rythme et ses erreurs. Ses étapes se modifient dans la liste. */
function GroupEditor({ collectionId, automation, step, onChange, onRename }: StepEditorProps) {
  const { t } = useApp().i18n;
  const patch = (fields: Partial<StepDraft>) => onChange(withFields(step, fields));
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-2 p-3">
        <StepId key={step.id} id={step.id} onRename={onRename} />
        <span className="text-fg-muted">
          {t("automation-group-count", { count: step.group?.steps?.length ?? 0 })}
        </span>
      </div>
      <Tabs defaultValue="loop">
        <TabsList aria-label={t("automation-group")} className="border-b border-border px-1">
          <TabsTrigger value="loop">{t("automation-tab-loop")}</TabsTrigger>
          <TabsTrigger value="collect">{t("automation-outputs")}</TabsTrigger>
          <TabsTrigger value="timing">{t("automation-tab-timing")}</TabsTrigger>
          <TabsTrigger value="errors">{t("automation-tab-errors")}</TabsTrigger>
        </TabsList>
        <TabsContent value="loop">
          <LoopFields step={step} patch={patch} />
        </TabsContent>
        <TabsContent value="collect">
          <CollectFields collectionId={collectionId} step={step} patch={patch} />
        </TabsContent>
        <TabsContent value="timing">
          <div className="flex max-w-2xl flex-col gap-2 p-3">
            <DelayBefore step={step} patch={patch} />
            <DelayField
              label={t("automation-delay")}
              placeholder={formatDelay(automation.defaults?.delayMs) || t("automation-none")}
              value={step.delayMs}
              onChange={(delayMs) => patch({ delayMs })}
            />
          </div>
        </TabsContent>
        <TabsContent value="errors">
          <div className="flex max-w-2xl flex-col gap-2 p-3">
            <FlowFields automation={automation} step={step} patch={patch} />
          </div>
        </TabsContent>
      </Tabs>
    </div>
  );
}

/** Étapes d'une branche : on peut les choisir, les retirer ou en ajouter une. */
function NestedSteps({
  automation,
  steps,
  onChange,
  onSelect,
}: {
  automation: AutomationDraft;
  steps: readonly StepDraft[];
  onChange(steps: StepDraft[]): void;
  onSelect?(id: string | undefined): void;
}) {
  const { t } = useApp().i18n;
  const taken = flatten(automation.steps).map((placed) => placed.step.id);
  const add = () => {
    const id = uniqueId(t("automation-step"), taken, "step");
    onChange([...steps, { id, http: { method: "GET", url: "" } }]);
    onSelect?.(id);
  };
  const move = (at: number, by: -1 | 1) => {
    const target = at + by;
    if (target < 0 || target >= steps.length) return;
    const next = [...steps];
    [next[at], next[target]] = [next[target]!, next[at]!];
    onChange(next);
  };
  return (
    <div className="flex flex-col gap-1">
      {steps.length === 0 && (
        <p className="px-2 text-fg-muted">{t("automation-branch-no-steps")}</p>
      )}
      {steps.map((child, at) => (
        <div key={child.id} className="flex items-center gap-1">
          <button
            type="button"
            aria-label={t("automation-branch-open", { step: child.id })}
            className="min-h-row min-w-0 flex-1 cursor-pointer truncate rounded-sm px-2 text-left hover:bg-bg-hover"
            onClick={() => onSelect?.(child.id)}
          >
            {child.id}
          </button>
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("automation-branch-up", { step: child.id })}
            disabled={at === 0}
            onClick={() => move(at, -1)}
          >
            <Icon name="action.up" />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("automation-branch-down", { step: child.id })}
            disabled={at === steps.length - 1}
            onClick={() => move(at, 1)}
          >
            <Icon name="action.down" />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("automation-branch-remove-step", { step: child.id })}
            onClick={() => onChange(steps.filter((other) => other.id !== child.id))}
          >
            <Icon name="action.delete" />
          </Button>
        </div>
      ))}
      <div>
        <Button variant="ghost" onClick={add}>
          <Icon name="action.new" />
          {t("automation-branch-add-step")}
        </Button>
      </div>
    </div>
  );
}

/** Réglages communs d'une étape qui porte des branches. */
function FlowTabs({
  automation,
  step,
  patch,
  children,
}: {
  automation: AutomationDraft;
  step: StepDraft;
  patch: Patch;
  children: ReactNode;
}) {
  const { t } = useApp().i18n;
  return (
    <Tabs defaultValue="flow">
      <TabsList aria-label={t("automation-branch")} className="border-b border-border px-1">
        <TabsTrigger value="flow">{t("automation-branch")}</TabsTrigger>
        <TabsTrigger value="loop">{t("automation-tab-loop")}</TabsTrigger>
        <TabsTrigger value="timing">{t("automation-tab-timing")}</TabsTrigger>
        <TabsTrigger value="errors">{t("automation-tab-errors")}</TabsTrigger>
      </TabsList>
      <TabsContent value="flow">{children}</TabsContent>
      <TabsContent value="loop">
        <LoopFields step={step} patch={patch} />
      </TabsContent>
      <TabsContent value="timing">
        <div className="flex max-w-2xl flex-col gap-2 p-3">
          <DelayBefore step={step} patch={patch} />
          <DelayField
            label={t("automation-delay")}
            placeholder={formatDelay(automation.defaults?.delayMs) || t("automation-none")}
            value={step.delayMs}
            onChange={(delayMs) => patch({ delayMs })}
          />
        </div>
      </TabsContent>
      <TabsContent value="errors">
        <div className="flex max-w-2xl flex-col gap-2 p-3">
          <FlowFields automation={automation} step={step} patch={patch} />
        </div>
      </TabsContent>
    </Tabs>
  );
}

/** Branches conditionnelles : la première condition vraie, sinon `else`. */
function BranchEditor({ automation, step, onChange, onRename, onSelect }: StepEditorProps) {
  const { t } = useApp().i18n;
  const patch = (fields: Partial<StepDraft>) => onChange(withFields(step, fields));
  const branches = step.branch ?? [];
  const setBranches = (next: BranchDraft[]) => patch({ branch: next.length ? next : undefined });
  const setWhen = (at: number, when: string) =>
    setBranches(branches.map((branch, i) => (i === at ? { ...branch, when } : branch)));
  const setElse = (at: number, yes: boolean) => {
    let next = branches.map((branch, i) => {
      if (i === at) {
        return yes
          ? { ...branch, when: undefined, else: true }
          : { ...branch, else: undefined, when: branch.when ?? "" };
      }
      return yes && branch.else ? { ...branch, else: undefined, when: branch.when ?? "" } : branch;
    });
    if (yes) {
      const chosen = next[at]!;
      next = [...next.filter((_, i) => i !== at), chosen];
    }
    setBranches(next);
  };
  const addBranch = () => {
    const at = branches.at(-1)?.else ? branches.length - 1 : branches.length;
    const next = [...branches];
    next.splice(at, 0, { when: "", steps: [] });
    setBranches(next);
  };
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-2 p-3">
        <StepId key={step.id} id={step.id} onRename={onRename} />
        <span className="text-fg-muted">{t("automation-branch")}</span>
      </div>
      <FlowTabs automation={automation} step={step} patch={patch}>
        <div className="flex max-w-2xl flex-col gap-3 p-3">
          {branches.map((branch, at) => (
            <section key={at} className="flex flex-col gap-2 rounded-md border border-border p-2">
              <div className="flex flex-wrap items-center gap-2">
                <span className="font-semibold">
                  {t("automation-branch-rank", { index: at + 1 })}
                </span>
                {branch.else ? (
                  <span className="flex-1 text-fg-muted">{t("automation-branch-else")}</span>
                ) : (
                  <Input
                    className="min-w-40 flex-1 font-editor"
                    aria-label={t("automation-branch-when")}
                    placeholder={"{{ steps.login.status == 200 }}"}
                    spellCheck={false}
                    value={branch.when ?? ""}
                    onChange={(event) => setWhen(at, event.target.value)}
                  />
                )}
                <label className="flex items-center gap-1.5 text-fg-muted">
                  <input
                    type="checkbox"
                    checked={branch.else === true}
                    onChange={(event) => setElse(at, event.target.checked)}
                  />
                  {t("automation-branch-else")}
                </label>
                <Button
                  variant="ghost"
                  size="icon"
                  aria-label={t("automation-branch-remove", { index: at + 1 })}
                  onClick={() => setBranches(branches.filter((_, i) => i !== at))}
                >
                  <Icon name="action.delete" />
                </Button>
              </div>
              <NestedSteps
                automation={automation}
                steps={branch.steps ?? []}
                onSelect={onSelect}
                onChange={(steps) =>
                  setBranches(branches.map((other, i) => (i === at ? { ...other, steps } : other)))
                }
              />
            </section>
          ))}
          {branches.length === 0 && <p className="text-fg-muted">{t("automation-branch-empty")}</p>}
          <div>
            <Button variant="ghost" onClick={addBranch}>
              <Icon name="action.new" />
              {t("automation-branch-add")}
            </Button>
          </div>
        </div>
      </FlowTabs>
    </div>
  );
}

/** Branches lancées ensemble, réunies par `join`. */
function ParallelEditor({ automation, step, onChange, onRename, onSelect }: StepEditorProps) {
  const { t } = useApp().i18n;
  const patch = (fields: Partial<StepDraft>) => onChange(withFields(step, fields));
  const branches = step.parallel ?? [];
  const setBranches = (next: ParallelBranchDraft[]) =>
    patch({ parallel: next.length ? next : undefined });
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-2 p-3">
        <StepId key={step.id} id={step.id} onRename={onRename} />
        <span className="text-fg-muted">{t("automation-parallel")}</span>
      </div>
      <FlowTabs automation={automation} step={step} patch={patch}>
        <div className="flex max-w-2xl flex-col gap-3 p-3">
          <Field label={t("automation-parallel-join")}>
            <Select
              value={step.join ?? "all"}
              onChange={(event) =>
                patch({ join: event.target.value === "any" ? "any" : undefined })
              }
            >
              <option value="all">{t("automation-parallel-join-all")}</option>
              <option value="any">{t("automation-parallel-join-any")}</option>
            </Select>
          </Field>
          {branches.map((branch, at) => (
            <section key={at} className="flex flex-col gap-2 rounded-md border border-border p-2">
              <div className="flex items-center gap-2">
                <span className="font-semibold">
                  {t("automation-branch-rank", { index: at + 1 })}
                </span>
                <span className="flex-1" />
                <Button
                  variant="ghost"
                  size="icon"
                  aria-label={t("automation-branch-remove", { index: at + 1 })}
                  onClick={() => setBranches(branches.filter((_, i) => i !== at))}
                >
                  <Icon name="action.delete" />
                </Button>
              </div>
              <NestedSteps
                automation={automation}
                steps={branch.steps ?? []}
                onSelect={onSelect}
                onChange={(steps) =>
                  setBranches(branches.map((other, i) => (i === at ? { ...other, steps } : other)))
                }
              />
            </section>
          ))}
          {branches.length === 0 && (
            <p className="text-fg-muted">{t("automation-parallel-empty")}</p>
          )}
          <div>
            <Button variant="ghost" onClick={() => setBranches([...branches, { steps: [] }])}>
              <Icon name="action.new" />
              {t("automation-parallel-add")}
            </Button>
          </div>
        </div>
      </FlowTabs>
    </div>
  );
}

/** Étape qui envoie une requête, une fois celle-ci lue. */
function RequestStep({
  collectionId,
  automation,
  step,
  entry,
  onChange,
  onRename,
}: StepEditorProps) {
  const { i18n, transport } = useApp();
  const [base, setBase] = useState<AnyRequestDraft>();
  const [loadError, setLoadError] = useState<CoreError>();
  const own = ownForm(step);
  const path = own ? undefined : entry?.path;

  useEffect(() => {
    if (!path) return;
    let live = true;
    transport
      .requestRead(collectionId, path)
      .then((value) => live && setBase(value as unknown as AnyRequestDraft))
      .catch((error: CoreError) => live && setLoadError(error));
    return () => {
      live = false;
    };
  }, [transport, collectionId, path]);

  if (loadError) return <Empty illustration="load-error" text={i18n.error(loadError)} />;
  if (!own && !entry) {
    return (
      <Empty
        illustration="load-error"
        text={i18n.error({ code: "automation-request-missing", args: { step: step.id } })}
      />
    );
  }
  if (!own && !base) {
    return (
      <p role="status" className="p-4 text-fg-muted">
        {i18n.t("request-loading")}
      </p>
    );
  }
  return (
    <LoadedStep
      // Détacher ou rattacher l'étape change la base de l'édition.
      key={own ?? "request"}
      collectionId={collectionId}
      automation={automation}
      step={step}
      path={pathOf(step, own ? undefined : entry)}
      base={own ? undefined : base}
      onChange={onChange}
      onRename={onRename}
    />
  );
}

function LoadedStep({
  collectionId,
  automation,
  step,
  path,
  base,
  onChange,
  onRename,
}: {
  collectionId: string;
  automation: AutomationDraft;
  step: StepDraft;
  path: string;
  base?: AnyRequestDraft;
  onChange(step: StepDraft): void;
  onRename(id: string): void;
}) {
  const { i18n, transport, trees } = useApp();
  const { t } = i18n;
  const [error, setError] = useState<CoreError>();
  const own = ownForm(step);
  // La saisie garde ce qu'un `override` ne sait pas dire (ligne retirée ou renommée).
  const toStep = (draft: AnyRequestDraft): StepDraft =>
    withFields(
      step,
      own
        ? { [own]: inlineOf(draft, draft.name !== step.id) }
        : { override: base && diffRequest(base, draft) },
    );
  const [draft, setDraft] = useLocal(
    own ? step[own] : step.override,
    () => requestOf(automation, step, base)!,
    (local) => (own ? toStep(local)[own] : toStep(local).override),
  );
  const edit = (change: (draft: AnyRequestDraft) => AnyRequestDraft) => {
    const next = change(draft);
    setDraft(next);
    onChange(toStep(next));
  };
  const patch = (fields: Partial<StepDraft>) => onChange(withFields(step, fields));

  const detach = () => {
    setError(undefined);
    // L'auth héritée du dossier de la requête n'atteint pas une requête intégrée : la copier.
    const inherits = !draft.auth || draft.auth.type === "inherit";
    const ready = inherits
      ? transport
          .requestAuth(collectionId, path, draft as never)
          .then(({ config, kind }) =>
            kind === "none" ? draft : { ...draft, auth: config as RequestDraft["auth"] },
          )
      : Promise.resolve(draft);
    ready
      .then((request) =>
        patch({
          request: undefined,
          override: undefined,
          [isGraphql(draft) ? "graphql" : isSoap(draft) ? "soap" : "http"]: inlineOf(
            request as AnyRequestDraft,
            true,
          ),
        }),
      )
      .catch((reason: CoreError) => setError(reason));
  };
  const addToCollection = async () => {
    setError(undefined);
    try {
      const name = draft.name || step.id;
      const created = await transport.itemCreate(
        collectionId,
        own === "http" || !own ? "request" : own,
        null,
        name,
      );
      const file = (await transport.requestRead(collectionId, created)) as unknown as RequestDraft;
      const { format, id, order } = file;
      await transport.requestSave(
        collectionId,
        created,
        withFields({ ...draft, name: file.name } as RequestDraft, { format, id, order }) as never,
      );
      patch({ http: undefined, graphql: undefined, soap: undefined, request: id });
    } catch (reason) {
      setError(reason as CoreError);
    }
  };
  const shared = !own;
  const entry = trees
    .get(collectionId)
    .entries()
    .find((e) => e.id === step.request);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 flex-col gap-2 border-b border-border p-3">
        <div className="flex flex-wrap items-center gap-2">
          <StepId key={step.id} id={step.id} onRename={onRename} />
          <span className="min-w-0 flex-1 truncate text-fg-muted">
            {shared
              ? t(step.override ? "automation-step-changed" : "automation-step-shared", {
                  name: entry?.name ?? "",
                })
              : t("automation-step-own")}
          </span>
          {shared && step.override && (
            <Button variant="ghost" onClick={() => patch({ override: undefined })}>
              {t("automation-override-reset")}
            </Button>
          )}
          {shared ? (
            <Button title={t("automation-detach-hint")} onClick={detach}>
              {t("automation-detach")}
            </Button>
          ) : (
            <Button title={t("automation-attach-hint")} onClick={() => void addToCollection()}>
              {t("automation-attach")}
            </Button>
          )}
        </div>
        <div className="flex">
          <RequestBar draft={draft} edit={edit} onError={setError} />
        </div>
        <UrlVariables collectionId={collectionId} path={path} url={draft.url ?? ""} />
        <ErrorText error={error} />
      </div>
      <RequestTabs
        collectionId={collectionId}
        path={path}
        draft={draft}
        edit={edit}
        extra={[
          {
            name: "extract",
            label: (
              <>
                {t("automation-tab-extract")}
                <span className="text-[0.85em] text-accent empty:hidden">
                  {Object.keys(step.extract ?? {}).length || null}
                </span>
              </>
            ),
            content: <ExtractTab step={step} patch={patch} />,
          },
          {
            name: "loop",
            label: (
              <>
                {t("automation-tab-loop")}
                {step.loop && <Icon name="automation.loop" className="size-3.5 text-accent" />}
              </>
            ),
            content: <LoopFields step={step} patch={patch} />,
          },
          {
            name: "collect",
            label: (
              <>
                {t("automation-tab-collect")}
                <span className="text-[0.85em] text-accent empty:hidden">
                  {step.outputs?.length || null}
                </span>
              </>
            ),
            content: <CollectFields collectionId={collectionId} step={step} patch={patch} />,
          },
          {
            name: "timing",
            label: t("automation-tab-timing"),
            content: (
              <div className="flex max-w-2xl flex-col gap-2 p-3">
                <DelayBefore step={step} patch={patch} />
                <TimingFields value={step} defaults={automation.defaults} onChange={patch} />
              </div>
            ),
          },
          {
            name: "errors",
            label: t("automation-tab-errors"),
            content: <ErrorsTab automation={automation} step={step} patch={patch} />,
          },
        ]}
      />
    </div>
  );
}

/** Identifiant de l'étape, validé en quittant le champ. */
function StepId({ id, onRename }: { id: string; onRename(id: string): void }) {
  const { t } = useApp().i18n;
  const commit = (field: HTMLInputElement) => {
    const wanted = field.value.trim();
    // Accepté, le nouvel identifiant recrée ce champ ; refusé, l'ancien revient.
    field.value = id;
    if (wanted && wanted !== id) onRename(wanted);
  };
  return (
    <Input
      className="w-44 font-semibold"
      aria-label={t("automation-step-id")}
      title={t("automation-step-id")}
      defaultValue={id}
      onBlur={(e) => commit(e.target)}
      onKeyDown={(e) => {
        if (e.key === "Enter") commit(e.currentTarget);
      }}
    />
  );
}

type Patch = (fields: Partial<StepDraft>) => void;
type ExtractRow = ExtractorDraft & { name: string; header?: string };

/** Champ du motif, selon l'origine de la valeur. */
const PATTERN: Record<ExtractFrom, { key: keyof ExtractRow; placeholder: string } | undefined> = {
  body: { key: "path", placeholder: "$.access_token" },
  header: { key: "header", placeholder: "Location" },
  cookie: { key: "header", placeholder: "session" },
  regex: { key: "pattern", placeholder: "id=(\\d+)" },
  script: { key: "code", placeholder: "pm.response.json().id" },
  status: undefined,
};

// L'extracteur a son propre champ `name` (header, cookie) : `header` dans le tableau.
const extractRows = (map: StepDraft["extract"]): ExtractRow[] =>
  Object.entries(map ?? {}).map(([name, { name: header, ...rest }]) => ({ ...rest, header, name }));
const extractMap = (rows: readonly ExtractRow[]): StepDraft["extract"] =>
  compact(
    Object.fromEntries(
      rows
        .filter((row) => row.name.trim())
        .map(({ name, header, ...rest }) => [
          name.trim(),
          compact({ ...rest, name: header }) as ExtractorDraft,
        ]),
    ),
  );

const withRows = (map: Record<string, string> | undefined) =>
  Object.entries(map ?? {}).map(([name, value]) => ({ name, value }));
const withMap = (rows: readonly { name: string; value: string }[]) =>
  rows.some((row) => row.name.trim())
    ? Object.fromEntries(
        rows.filter((row) => row.name.trim()).map((row) => [row.name.trim(), row.value]),
      )
    : undefined;

function ExtractTab({ step, patch }: { step: StepDraft; patch: Patch }) {
  const { t } = useApp().i18n;
  const [rows, setRows] = useLocal(step.extract, extractRows, extractMap);
  const [vars, setVars] = useLocal(step.with, withRows, withMap);
  return (
    <div className="flex flex-col gap-6 p-3">
      <section className="flex flex-col gap-2">
        <h2 className="font-semibold">{t("automation-extract")}</h2>
        <p className="text-fg-muted">{t("automation-extract-hint", { step: step.id })}</p>
        <RowsTable<ExtractRow>
          label={t("automation-extract")}
          columns={[
            "request-kv-name",
            "automation-extract-from",
            "automation-extract-pattern",
            "automation-extract-default",
            "automation-extract-secret",
            "automation-extract-save",
          ]}
          rows={rows}
          blank={{ name: "", from: "body" }}
          onChange={(next) => {
            setRows(next);
            patch({ extract: extractMap(next) });
          }}
        >
          {(row, update, real) => {
            // Un XPath écrit à la main dans le fichier reste modifiable ici.
            const pattern =
              row.from === "body" && row.xpath !== undefined
                ? { key: "xpath" as const, placeholder: "//id/text()" }
                : PATTERN[row.from];
            return (
              <>
                <td className="py-0.5">
                  <input
                    className={`${cellInput} min-w-28`}
                    aria-label={t("request-kv-name")}
                    placeholder={real ? undefined : t("request-kv-name")}
                    spellCheck={false}
                    value={row.name}
                    onChange={(e) => update({ name: e.target.value })}
                  />
                </td>
                <td className="py-0.5">
                  <Select
                    className="w-full min-w-36"
                    aria-label={t("automation-extract-from")}
                    value={pattern?.key === "xpath" ? "xpath" : row.from}
                    onChange={(e) => {
                      const text = String(row[pattern?.key ?? "path"] ?? "");
                      const xpath = e.target.value === "xpath";
                      const from = (xpath ? "body" : e.target.value) as ExtractFrom;
                      const key = xpath ? "xpath" : PATTERN[from]?.key;
                      // Le motif saisi suit le nouveau type, les autres champs partent.
                      update({
                        path: undefined,
                        xpath: undefined,
                        pattern: undefined,
                        header: undefined,
                        code: undefined,
                        group: undefined,
                        from,
                        ...(key && { [key]: text }),
                      });
                    }}
                  >
                    {EXTRACT_FROM.flatMap((from) =>
                      from === "body" ? [from, "xpath"] : [from],
                    ).map((from) => (
                      <option key={from} value={from}>
                        {t(`automation-from-${from}`)}
                      </option>
                    ))}
                  </Select>
                </td>
                <td className="py-0.5">
                  {pattern && (
                    <input
                      className={`${cellInput} min-w-48 font-editor`}
                      aria-label={t("automation-extract-pattern")}
                      placeholder={pattern.placeholder}
                      spellCheck={false}
                      value={String(row[pattern.key] ?? "")}
                      onChange={(e) => update({ [pattern.key]: e.target.value })}
                    />
                  )}
                </td>
                <td className="py-0.5">
                  <input
                    className={`${cellInput} min-w-20`}
                    aria-label={t("automation-extract-default")}
                    spellCheck={false}
                    value={row.default ?? ""}
                    onChange={(e) => update({ default: e.target.value })}
                  />
                </td>
                <td className="text-center">
                  <input
                    type="checkbox"
                    className="align-middle"
                    aria-label={t("automation-extract-secret")}
                    checked={row.secret === true}
                    onChange={(e) => update({ secret: e.target.checked || undefined })}
                  />
                </td>
                <td className="text-center">
                  <input
                    type="checkbox"
                    className="align-middle"
                    aria-label={t("automation-extract-save")}
                    checked={row.saveTo === "environment"}
                    onChange={(e) =>
                      update({ saveTo: e.target.checked ? "environment" : undefined })
                    }
                  />
                </td>
              </>
            );
          }}
        </RowsTable>
      </section>
      <section className="flex flex-col gap-2">
        <h2 className="font-semibold">{t("automation-with")}</h2>
        <p className="text-fg-muted">{t("automation-with-hint")}</p>
        <RowsTable
          label={t("automation-with")}
          columns={["request-kv-name", "request-kv-value"]}
          rows={vars}
          blank={{ name: "", value: "" }}
          onChange={(next) => {
            setVars(next);
            patch({ with: withMap(next) });
          }}
        >
          {(row, update, real) =>
            (["name", "value"] as const).map((column) => (
              <td key={column} className="py-0.5">
                <input
                  className={cellInput}
                  aria-label={t(`request-kv-${column}`)}
                  placeholder={real ? undefined : t(`request-kv-${column}`)}
                  spellCheck={false}
                  value={row[column]}
                  onChange={(e) => update({ [column]: e.target.value })}
                />
              </td>
            ))
          }
        </RowsTable>
      </section>
    </div>
  );
}

function DelayBefore({ step, patch }: { step: StepDraft; patch: Patch }) {
  const { t } = useApp().i18n;
  return (
    <DelayField
      label={t("automation-delay-before")}
      placeholder={t("automation-none")}
      value={step.delayBeforeMs}
      onChange={(delayBeforeMs) => patch({ delayBeforeMs })}
    />
  );
}

/** Condition et suite d'un échec, d'une requête ou d'un groupe. */
function FlowFields({
  automation,
  step,
  patch,
}: {
  automation: AutomationDraft;
  step: StepDraft;
  patch: Patch;
}) {
  const { t } = useApp().i18n;
  return (
    <>
      <Field label={t("automation-if")}>
        <Input
          className="font-editor"
          placeholder={"{{ steps.login.status == 200 }}"}
          value={step.if ?? ""}
          onChange={(e) => patch({ if: e.target.value || undefined })}
        />
      </Field>
      <OnErrorField
        value={step.onError}
        inherited={automation.defaults?.onError}
        onChange={(onError) => patch({ onError })}
      />
    </>
  );
}

function ErrorsTab({
  automation,
  step,
  patch,
}: {
  automation: AutomationDraft;
  step: StepDraft;
  patch: Patch;
}) {
  const { t } = useApp().i18n;
  const timeoutId = useId();
  const { retry, reauth } = step;
  const order = flatten(automation.steps).map((placed) => placed.step);
  // Se reconnecter relance une requête seule, pas un groupe ni une boucle.
  const earlier = order
    .slice(0, order.indexOf(step))
    .flatMap((s) => (s.group || s.loop || s.paginate ? [] : [s.id]));
  const setRetry = (fields: Partial<RetryDraft>) =>
    patch({ retry: retry && withFields(retry, fields) });
  return (
    <div className="flex max-w-2xl flex-col gap-2 p-3">
      <FlowFields automation={automation} step={step} patch={patch} />
      <StatusesField
        label={t("automation-expect")}
        placeholder={t("automation-expect-any")}
        value={step.expect?.status}
        onChange={(status) => patch({ expect: compact(withFields(step.expect ?? {}, { status })) })}
      />
      <h2 className="pt-3 font-semibold">{t("automation-retry")}</h2>
      <NumberField
        label={t("automation-retry-max")}
        placeholder={t("automation-none")}
        value={retry?.max}
        onChange={(max) =>
          patch({
            retry: max
              ? { onStatus: [429, 502, 503, 504], onTimeout: true, backoffMs: 1000, ...retry, max }
              : undefined,
          })
        }
      />
      {retry && (
        <>
          <NumberField
            label={t("automation-retry-backoff")}
            value={retry.backoffMs}
            onChange={(backoffMs) => setRetry({ backoffMs })}
          />
          <NumberField
            decimal
            label={t("automation-retry-factor")}
            placeholder="1"
            value={retry.factor}
            onChange={(factor) => setRetry({ factor })}
          />
          <StatusesField
            label={t("automation-retry-status")}
            value={retry.onStatus}
            onChange={(onStatus) => setRetry({ onStatus })}
          />
          <div className="flex items-center gap-2">
            <input
              id={timeoutId}
              type="checkbox"
              checked={retry.onTimeout === true}
              onChange={(e) => setRetry({ onTimeout: e.target.checked || undefined })}
            />
            <label htmlFor={timeoutId}>{t("automation-retry-timeout")}</label>
          </div>
        </>
      )}
      <h2 className="pt-3 font-semibold">{t("automation-reauth")}</h2>
      <p className="text-fg-muted">{t("automation-reauth-hint")}</p>
      <Field label={t("automation-reauth-step")}>
        <Select
          value={reauth?.rerun ?? ""}
          disabled={earlier.length === 0 && !reauth}
          onChange={(e) =>
            patch({
              reauth: e.target.value
                ? { onStatus: [401], ...reauth, rerun: e.target.value }
                : undefined,
            })
          }
        >
          <option value="">{t("automation-none")}</option>
          {/* Une valeur devenue invalide reste visible. */}
          {[...new Set([...earlier, ...(reauth ? [reauth.rerun] : [])])].map((id) => (
            <option key={id} value={id}>
              {id}
            </option>
          ))}
        </Select>
      </Field>
      {reauth && (
        <StatusesField
          label={t("automation-reauth-status")}
          placeholder="401"
          value={reauth.onStatus}
          onChange={(onStatus) => patch({ reauth: withFields(reauth, { onStatus }) })}
        />
      )}
    </div>
  );
}
