import { useEffect, useState, type ReactNode } from "react";
import type {
  CoreError,
  EnvironmentsState,
  EnvironmentView,
  GlobalVariable,
  JsonValue,
  VariableView,
} from "../bindings";
import { TeamPanel } from "../advanced";
import { useApp, useSecretType } from "../context";
import { Icon } from "../icons";
import type { VariableTarget } from "../environments/store";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { ColorPicker } from "../ui/color";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Input } from "../ui/field";
import { CellCheck, CellInput, DataTable, RowsTable } from "../ui/table";
import { Split } from "../ui/split";
import { SecretInput } from "./SecretPromptDialog";
import { ErrorText } from "../ui/notice";
import { TemplateText } from "./TemplateText";

interface VariableDraft {
  name?: string;
  value?: string | null;
  description?: string | null;
  secret?: boolean;
  enabled?: boolean;
  [key: string]: unknown;
}

interface EnvironmentDraft {
  format: number;
  id: string;
  name: string;
  color?: string | null;
  protected?: boolean;
  [key: string]: unknown;
}

/** Ligne éditée : la valeur d'un secret suit sa ligne, jamais son rang. */
interface VariableRow {
  data: VariableDraft;
  secretValue: string;
}

type Run = (action: () => Promise<unknown>) => void;

const NEW = "new";
const COLLECTION = "collection";
const GLOBALS = "globals";
const TEAM = "team";

/** Champ à montrer d'emblée : la valeur de la variable demandée. */
const showTarget = (row: HTMLTableRowElement | null) => {
  row?.scrollIntoView?.({ block: "center" });
  row?.querySelector<HTMLElement>("[data-value], input[type=password]")?.focus();
};

/** Environnements, variables de collection, globales et secrets d'équipe. */
export function VariablesDialog({
  collectionId,
  target,
  onClose,
}: {
  collectionId: string;
  /** Variable à montrer ; sans définition, elle est ajoutée à l'environnement actif. */
  target?: VariableTarget;
  onClose(): void;
}) {
  const { i18n, transport, environments } = useApp();
  const { t } = i18n;
  const store = environments.get(collectionId);
  const state = useSignal(store.state);
  const [selected, setSelected] = useState(GLOBALS);
  const [error, setError] = useState<CoreError>();

  const apply = store.set;
  const run: Run = (action) => {
    setError(undefined);
    action().catch((reason: CoreError) => setError(reason));
  };
  useEffect(() => {
    store.load().then(() => {
      const next = store.state();
      const active = next?.active ?? next?.environments[0]?.id ?? GLOBALS;
      if (target?.scope === "global") setSelected(GLOBALS);
      else if (target?.scope === "collection") setSelected(COLLECTION);
      else
        setSelected(
          next?.environments.find((env) => target?.scope && env.name === target.scopeName)?.id ??
            active,
        );
    }, setError);
  }, [store, target]);

  const environment = state?.environments.find((env) => env.id === selected);
  const scope = (key: string, content: ReactNode) => (
    <button
      key={key}
      type="button"
      aria-pressed={selected === key}
      className="flex h-row w-full cursor-pointer items-center gap-2 rounded-md px-2 text-left hover:bg-bg-hover aria-pressed:bg-bg-selected"
      onClick={() => {
        setError(undefined);
        setSelected(key);
      }}
    >
      {content}
    </button>
  );

  return (
    <Dialog
      title={t("variables-title")}
      className="top-[6vh] h-[86vh] max-h-[86vh] w-[min(1080px,94vw)]"
      onClose={onClose}
    >
      {!state && !error && (
        <p role="status" className="text-fg-muted">
          {t("variables-loading")}
        </p>
      )}
      <ErrorText error={error} />
      {state && (
        <Split id="variables" size={208}>
          <nav aria-label={t("variables-scopes")} className="min-w-0 flex-1 overflow-auto pr-2">
            {state.environments.map((env) =>
              scope(
                env.id,
                <>
                  <span
                    className="size-2.5 shrink-0 rounded-full"
                    style={{ background: env.color || "var(--uf-color-fg-muted)" }}
                  />
                  <span className="min-w-0 flex-1 truncate">{env.name}</span>
                  {env.protected && (
                    <Icon
                      name="env.protected"
                      label={t("variables-protected")}
                      className="text-warning"
                    />
                  )}
                  {env.active && <span className="text-accent">{t("variables-active")}</span>}
                </>,
              ),
            )}
            {scope(
              NEW,
              <>
                <Icon name="action.new" className="text-fg-muted" />
                {t("variables-new-environment")}
              </>,
            )}
            <hr className="my-1.5 border-border" />
            {scope(COLLECTION, t("variables-collection"))}
            {scope(GLOBALS, t("variables-globals"))}
            {!transport.essential && scope(TEAM, t("team-title"))}
          </nav>
          <div className="min-w-0 flex-1 overflow-auto pl-3">
            {(environment || selected === NEW) && (
              <EnvironmentEditor
                // Remonté après un enregistrement : repart de ce qui est écrit.
                key={environment ? JSON.stringify([environment.id, environment.draft]) : NEW}
                collectionId={collectionId}
                environment={environment}
                known={state.environments}
                target={target}
                run={run}
                onState={apply}
                onSelect={setSelected}
              />
            )}
            {selected === COLLECTION && (
              <CollectionVariables
                variables={state.collection}
                target={target?.name}
                onCurrent={(name, value) =>
                  run(async () =>
                    apply(
                      await transport.variableSetCurrent(
                        collectionId,
                        "collection",
                        null,
                        name,
                        value || null,
                      ),
                    ),
                  )
                }
              />
            )}
            {selected === GLOBALS && (
              <Globals
                key={JSON.stringify(state.globals)}
                globals={state.globals}
                target={target}
                run={run}
                onSaved={(globals) => apply({ ...state, globals })}
              />
            )}
            {selected === TEAM && (
              <TeamPanel
                collectionId={collectionId}
                environments={state.environments}
                run={run}
                reload={() => store.load()}
              />
            )}
          </div>
        </Split>
      )}
      <DialogActions>
        <Button onClick={onClose}>{t("diagnostics-close")}</Button>
      </DialogActions>
    </Dialog>
  );
}

/** Valeur courante : écrite à la sortie du champ, pas à chaque frappe. */
function CurrentInput({
  value,
  main = false,
  onCommit,
}: {
  value: string;
  /** Seule valeur modifiable de sa ligne. */
  main?: boolean;
  onCommit(value: string): void;
}) {
  const { t } = useApp().i18n;
  return (
    <CellInput
      key={value}
      data-value={main || undefined}
      aria-label={t("variables-current")}
      defaultValue={value}
      onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
      onBlur={(e) => {
        if (e.target.value !== value) onCommit(e.target.value);
      }}
    />
  );
}

function EnvironmentEditor({
  collectionId,
  environment,
  known,
  target,
  run,
  onState,
  onSelect,
}: {
  collectionId: string;
  /** Absent : nouvel environnement. */
  environment?: EnvironmentView;
  known: readonly EnvironmentView[];
  target?: VariableTarget;
  run: Run;
  onState(state: EnvironmentsState): void;
  onSelect(key: string): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [draft, setDraft] = useState<EnvironmentDraft>(
    () =>
      (environment?.draft as EnvironmentDraft | undefined) ?? {
        format: 1,
        id: "",
        name: t("variables-new-default-name"),
        color: null,
        protected: false,
      },
  );
  const [rows, setRows] = useState<readonly VariableRow[]>(() => {
    const list = (draft.variables as VariableDraft[] | undefined) ?? [];
    const added =
      target && !target.scope && !list.some(({ name }) => name === target.name)
        ? [{ name: target.name, value: "", secret: false, enabled: true }]
        : [];
    return [...list, ...added].map((data) => ({ data, secretValue: "" }));
  });
  const [confirming, setConfirming] = useState(false);

  const viewOf = (name: string | undefined) =>
    environment?.variables.find((variable) => variable.name === name);

  const save = () =>
    run(async () => {
      const named = rows
        .map((row) => ({ ...row, data: { ...row.data, name: row.data.name?.trim() ?? "" } }))
        .filter((row) => row.data.name !== "");
      const variables = named.map(({ data }) => {
        const copy: VariableDraft = { ...data };
        // La valeur d'un secret va au trousseau, jamais dans le fichier.
        if (copy.secret) delete copy.value;
        return copy;
      });
      let next = await transport.environmentSave(
        collectionId,
        { ...draft, variables } as unknown as JsonValue,
        environment?.path ?? null,
      );
      const before = new Set(known.map((env) => env.id));
      const id = environment?.id ?? next.environments.find((env) => !before.has(env.id))?.id;
      const secrets = named.filter((row) => row.data.secret && row.secretValue);
      try {
        if (id && secrets.length) {
          for (const row of secrets) {
            await transport.secretSet(collectionId, id, row.data.name, row.secretValue);
          }
          next = await transport.environmentsList(collectionId);
        }
        setRows((list) => list.map((row) => ({ ...row, secretValue: "" })));
      } finally {
        // Même si le trousseau refuse : le fichier est écrit, et un nouvel essai
        // ne doit pas créer un second environnement.
        onState(next);
        if (id) onSelect(id);
      }
    });

  return (
    <div className="flex flex-col gap-3">
      <div className="flex max-w-2xl flex-col gap-2">
        <Field label={t("variables-name")}>
          <Input
            value={draft.name}
            onChange={(e) => setDraft({ ...draft, name: e.target.value })}
          />
        </Field>
        <div className="flex items-center gap-2">
          <span className="flex-1">{t("variables-color")}</span>
          <ColorPicker
            label={t("variables-color")}
            inputLabel={t("collection-color-value")}
            value={draft.color ?? ""}
            onChange={(color) => setDraft({ ...draft, color })}
          />
          <Button disabled={!draft.color} onClick={() => setDraft({ ...draft, color: null })}>
            {t("collection-no-color")}
          </Button>
        </div>
        <label className="flex h-row items-center gap-2">
          <input
            type="checkbox"
            checked={draft.protected === true}
            onChange={(e) => setDraft({ ...draft, protected: e.target.checked })}
          />
          {t("variables-protected")}
        </label>
      </div>
      <RowsTable<VariableRow>
        label={t("variables-list")}
        className="min-w-120"
        columns={[
          "request-kv-enabled-column",
          "request-kv-name",
          "variables-initial",
          "variables-current",
          "variables-secret",
          "request-kv-description",
        ]}
        rows={rows}
        blank={{ data: { name: "", value: "", secret: false, enabled: true }, secretValue: "" }}
        add={t("variables-add")}
        isOff={({ data }) => data.enabled === false}
        rowRef={({ data }) => (target && data.name === target.name ? showTarget : undefined)}
        onChange={setRows}
      >
        {({ data, secretValue }, update) => {
          const view = viewOf(data.name);
          const patch = (change: Partial<VariableDraft>) =>
            update({ data: { ...data, ...change } });
          return (
            <>
              <CellCheck
                label={t("request-kv-enabled", { name: data.name || t("request-kv-unnamed") })}
                checked={data.enabled !== false}
                onChange={(e) => patch({ enabled: e.target.checked })}
              />
              <td>
                <CellInput
                  aria-label={t("request-kv-name")}
                  value={data.name ?? ""}
                  onChange={(e) => patch({ name: e.target.value })}
                />
              </td>
              {data.secret ? (
                <td colSpan={2} className="px-2">
                  <SecretInput
                    value={secretValue}
                    placeholder={t(
                      view?.defined ? "variables-secret-defined" : "variables-secret-missing",
                    )}
                    onChange={(value) => update({ secretValue: value })}
                  />
                </td>
              ) : (
                <>
                  <td>
                    <CellInput
                      aria-label={t("variables-initial")}
                      data-value
                      value={data.value ?? ""}
                      onChange={(e) => patch({ value: e.target.value })}
                    />
                  </td>
                  <td>
                    {/* Une variable pas encore enregistrée n'a pas de valeur courante. */}
                    {environment && view && (
                      <CurrentInput
                        value={view.current ?? ""}
                        onCommit={(value) =>
                          run(async () =>
                            onState(
                              await transport.variableSetCurrent(
                                collectionId,
                                "environment",
                                environment.id,
                                view.name,
                                value || null,
                              ),
                            ),
                          )
                        }
                      />
                    )}
                  </td>
                </>
              )}
              <CellCheck
                label={t("variables-secret")}
                checked={data.secret === true}
                onChange={(e) => patch({ secret: e.target.checked })}
              />
              <td>
                <CellInput
                  aria-label={t("request-kv-description")}
                  value={data.description ?? ""}
                  onChange={(e) => patch({ description: e.target.value })}
                />
              </td>
            </>
          );
        }}
      </RowsTable>
      <div className="flex flex-wrap gap-2">
        <Button variant="primary" disabled={!draft.name.trim()} onClick={save}>
          {t("variables-save-environment")}
        </Button>
        <span className="flex-1" />
        {environment && (
          <>
            <Button
              disabled={environment.active}
              onClick={() =>
                run(async () =>
                  onState(await transport.environmentActivate(collectionId, environment.id)),
                )
              }
            >
              {t("variables-activate")}
            </Button>
            <Button variant="danger" onClick={() => setConfirming(true)}>
              {t("variables-delete-environment")}
            </Button>
          </>
        )}
      </div>
      {confirming && environment && (
        <Dialog title={t("variables-delete-environment")} onClose={() => setConfirming(false)}>
          <p>{t("variables-delete-confirm", { name: environment.name })}</p>
          <DialogActions>
            <Button onClick={() => setConfirming(false)}>{t("collection-cancel")}</Button>
            <Button
              variant="danger"
              onClick={() => {
                setConfirming(false);
                run(async () => {
                  const next = await transport.environmentDelete(collectionId, environment.path);
                  onState(next);
                  onSelect(next.active ?? next.environments[0]?.id ?? GLOBALS);
                });
              }}
            >
              {t("variables-delete-environment")}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </div>
  );
}

function CollectionVariables({
  variables,
  target,
  onCurrent,
}: {
  variables: readonly VariableView[];
  target?: string;
  onCurrent(name: string, value: string): void;
}) {
  const { t } = useApp().i18n;
  return (
    <div className="flex flex-col gap-2">
      <h2 className="font-semibold">{t("variables-collection")}</h2>
      <p className="text-fg-muted">{t("variables-collection-hint")}</p>
      <DataTable
        className="min-w-120"
        columns={["request-kv-name", "variables-initial", "variables-current"]}
      >
        {variables.map((variable) => (
          <tr
            key={variable.name}
            ref={variable.name === target ? showTarget : undefined}
            className="h-row border-b border-border"
          >
            <td className="px-2">{variable.name}</td>
            <td className="px-2">
              <TemplateText text={variable.initial ?? ""} />
            </td>
            <td>
              <CurrentInput
                main
                value={variable.current ?? ""}
                onCommit={(value) => onCurrent(variable.name, value)}
              />
            </td>
          </tr>
        ))}
      </DataTable>
    </div>
  );
}

function Globals({
  globals,
  target,
  run,
  onSaved,
}: {
  globals: readonly GlobalVariable[];
  target?: VariableTarget;
  run: Run;
  onSaved(globals: GlobalVariable[]): void;
}) {
  const secretType = useSecretType();
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [rows, setRows] = useState(() => {
    const added = target && !target.scope ? [{ name: target.name, value: "", secret: false }] : [];
    return [...globals, ...added];
  });
  const save = () =>
    run(async () => {
      const wanted = rows.filter((row) => row.name.trim() !== "");
      let last = [...globals];
      for (const old of globals) {
        if (!wanted.some((row) => row.name === old.name)) {
          last = await transport.globalDelete(old.name);
        }
      }
      for (const row of wanted) last = await transport.globalSet(row.name, row.value, row.secret);
      onSaved(last);
    });
  return (
    <div className="flex flex-col gap-3">
      <h2 className="font-semibold">{t("variables-globals")}</h2>
      <RowsTable<GlobalVariable>
        label={t("variables-globals")}
        className="min-w-120"
        columns={["request-kv-name", "request-kv-value", "variables-secret"]}
        rows={rows}
        blank={{ name: "", value: "", secret: false }}
        add={t("variables-add-global")}
        reorder={false}
        rowRef={({ name }) => (target && name === target.name ? showTarget : undefined)}
        onChange={setRows}
      >
        {(row, update) => (
          <>
            <td>
              <CellInput
                aria-label={t("request-kv-name")}
                value={row.name}
                onChange={(e) => update({ name: e.target.value })}
              />
            </td>
            <td>
              <CellInput
                type={row.secret ? secretType : "text"}
                aria-label={t("request-kv-value")}
                data-value
                value={row.value}
                onChange={(e) => update({ value: e.target.value })}
              />
            </td>
            <CellCheck
              label={t("variables-secret")}
              checked={row.secret}
              onChange={(e) => update({ secret: e.target.checked })}
            />
          </>
        )}
      </RowsTable>
      <div className="flex gap-2">
        <Button variant="primary" onClick={save}>
          {t("variables-save-globals")}
        </Button>
      </div>
    </div>
  );
}
