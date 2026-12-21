import type { Completion } from "@codemirror/autocomplete";
import { createSignal, For, Show } from "solid-js";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { CodeEditor } from "./CodeEditor";
import type { ScriptsDraft } from "./model";

/** Complétions de l'API de scripts embarquée (les définitions restent hors ligne). */
const SCRIPT_COMPLETIONS: readonly Completion[] = [
  {
    label: "pm.test",
    type: "function",
    detail: "pm.test(name, fn)",
    apply: 'pm.test("test", () => {\n  \n});',
  },
  { label: "pm.expect", type: "function", apply: "pm.expect()" },
  { label: "pm.response.json()", type: "function", apply: "pm.response.json()" },
  { label: "pm.response.text()", type: "function", apply: "pm.response.text()" },
  {
    label: "pm.response.to.have.status",
    type: "function",
    apply: "pm.response.to.have.status(200)",
  },
  { label: "pm.environment.get", type: "function", apply: 'pm.environment.get("name")' },
  { label: "pm.environment.set", type: "function", apply: 'pm.environment.set("name", value)' },
  { label: "pm.environment.unset", type: "function", apply: 'pm.environment.unset("name")' },
  { label: "pm.variables.get", type: "function", apply: 'pm.variables.get("name")' },
  { label: "pm.variables.set", type: "function", apply: 'pm.variables.set("name", value)' },
  {
    label: "pm.variables.replaceIn",
    type: "function",
    apply: 'pm.variables.replaceIn("{{name}}")',
  },
  {
    label: "pm.collectionVariables.get",
    type: "function",
    apply: 'pm.collectionVariables.get("name")',
  },
  { label: "pm.globals.set", type: "function", apply: 'pm.globals.set("name", value)' },
  { label: "pm.iterationData.get", type: "function", apply: 'pm.iterationData.get("name")' },
  { label: "pm.cookies.get", type: "function", apply: 'pm.cookies.get("name")' },
  {
    label: "pm.sendRequest",
    type: "function",
    apply: 'pm.sendRequest("https://", (err, res) => {\n  \n});',
  },
  {
    label: "pm.execution.setNextRequest",
    type: "function",
    apply: 'pm.execution.setNextRequest("name")',
  },
  { label: "pm.execution.skipRequest", type: "function", apply: "pm.execution.skipRequest()" },
  { label: "pm.require", type: "function", apply: 'pm.require("lib/name")' },
  { label: "uf.output", type: "function", apply: 'uf.output("name", value)' },
  { label: "uf.steps", type: "variable" },
];

const DIALECTS = ["pm", "insomnia", "bru", "jetbrains"] as const;

/** Onglet Scripts : code pre-request et post-response, approbation et aide.
 *  Les modifications de code sont enregistrées par l'éditeur de requête. */
export function ScriptsTab(props: {
  collectionId: string;
  scripts?: ScriptsDraft;
  onChange(scripts: ScriptsDraft | undefined): void;
}) {
  const { i18n, transport, collections } = useApp();
  const { t, error } = i18n;
  const [trusting, setTrusting] = createSignal(false);
  const [trustError, setTrustError] = createSignal<CoreError>();
  const trusted = () => collections.byId(props.collectionId)?.trusted !== false;

  const change = (key: "preRequest" | "postResponse", value: string) => {
    const next: ScriptsDraft = { ...props.scripts };
    if (value === "") delete next[key];
    else next[key] = value;
    if (Object.keys(next).length === 0) props.onChange(undefined);
    else props.onChange(next);
  };
  const changeDialect = (dialect: string) => {
    const next: ScriptsDraft = { ...props.scripts };
    if (dialect === "pm") delete next.dialect;
    else next.dialect = dialect;
    props.onChange(Object.keys(next).length === 0 ? undefined : next);
  };
  const approve = async () => {
    setTrusting(true);
    setTrustError(undefined);
    try {
      await transport.collectionTrust(props.collectionId, true);
      await collections.refresh();
    } catch (reason) {
      setTrustError(reason as CoreError);
    } finally {
      setTrusting(false);
    }
  };
  const lint = (code: string) => transport.scriptLint(code, props.scripts?.dialect ?? "pm");

  return (
    <div class="uf-scripts">
      <Show when={!trusted()}>
        <div class="uf-scripts-warning" role="alert">
          <p>{t("scripts-untrusted")}</p>
          <button type="button" class="uf-primary" disabled={trusting()} onClick={approve}>
            {t("scripts-approve")}
          </button>
          <Show when={trustError()}>{(reason) => <p class="uf-error">{error(reason())}</p>}</Show>
        </div>
      </Show>
      <label class="uf-scripts-dialect">
        <span>{t("scripts-dialect")}</span>
        <select
          value={props.scripts?.dialect ?? "pm"}
          onChange={(event) => changeDialect(event.currentTarget.value)}
        >
          <For each={DIALECTS}>{(dialect) => <option value={dialect}>{dialect}</option>}</For>
        </select>
      </label>
      <section class="uf-script-section">
        <h3>{t("scripts-pre-request")}</h3>
        <p class="uf-muted">{t("scripts-pre-hint")}</p>
        <div class="uf-body-editor">
          <CodeEditor
            value={props.scripts?.preRequest ?? ""}
            language="javascript"
            label={t("scripts-pre-request")}
            completions={SCRIPT_COMPLETIONS}
            lint={lint}
            onChange={(value) => change("preRequest", value)}
          />
        </div>
      </section>
      <section class="uf-script-section">
        <h3>{t("scripts-post-response")}</h3>
        <p class="uf-muted">{t("scripts-post-hint")}</p>
        <div class="uf-body-editor">
          <CodeEditor
            value={props.scripts?.postResponse ?? ""}
            language="javascript"
            label={t("scripts-post-response")}
            completions={SCRIPT_COMPLETIONS}
            lint={lint}
            onChange={(value) => change("postResponse", value)}
          />
        </div>
      </section>
    </div>
  );
}
