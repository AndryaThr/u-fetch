import { ifNotIn, type Completion, type CompletionContext } from "@codemirror/autocomplete";
import { javascriptLanguage } from "@codemirror/lang-javascript";
import { lintGutter, linter, type Diagnostic } from "@codemirror/lint";
import type { Extension } from "@codemirror/state";
import type { ScriptDiagnostic } from "../bindings";

/** Complétions de l'API de scripts embarquée (les définitions restent hors ligne). */
const COMPLETIONS: readonly Completion[] = [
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
  { label: "uf.graphql.data", type: "function", apply: 'uf.graphql.data("path")' },
  { label: "uf.graphql.errors", type: "function", apply: "uf.graphql.errors()" },
];

/** Complète `pm.…` et `uf.…` d'un bloc, points compris ; rien dans une chaîne ou un commentaire. */
const complete = ifNotIn(
  ["String", "TemplateString", "LineComment", "BlockComment"],
  (context: CompletionContext) => {
    const word = context.matchBefore(/[\w$.]+/);
    if (!word && !context.explicit) return null;
    return { from: word?.from ?? context.pos, options: COMPLETIONS, validFor: /^[\w$.]*$/ };
  },
);

/** Aides d'un éditeur de script : API complétée, syntaxe vérifiée par le cœur sans exécution. */
export function scriptExtensions(
  lint: (code: string) => Promise<readonly ScriptDiagnostic[]>,
): Extension {
  return [
    javascriptLanguage.data.of({ autocomplete: complete }),
    lintGutter(),
    linter(
      async ({ state: { doc } }) => {
        const found = await lint(doc.toString()).catch(() => []);
        return found.map(({ line, message }): Diagnostic => {
          const { from, to } = doc.line(Math.min(Math.max(line ?? 1, 1), doc.lines));
          return { from, to, severity: "error", message };
        });
      },
      { delay: 450 },
    ),
  ];
}
