import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { json, jsonLanguage } from "@codemirror/lang-json";
import { yaml, yamlLanguage } from "@codemirror/lang-yaml";
import { lintGutter, setDiagnostics } from "@codemirror/lint";
import type { EditorView } from "@codemirror/view";
import { useEffect, useMemo, useRef, useState } from "react";
import type { SpecDiagnostic, SpecReport } from "../bindings";
import { useApp } from "../context";
import { offsetOf } from "../editor/marks";
import type { I18n } from "../i18n";
import { CodeEditor } from "../request/CodeEditor";
import { Method } from "../ui/method";
import { Split } from "../ui/split";
import type { Transport } from "../transport";
import { jsonPlace, yamlPlace } from "./paths";

/** Attente avant de relire un texte en cours de frappe. */
const PAUSE = 300;

/** Message traduit ; les fautes de syntaxe gardent celui du lecteur. */
export function specMessage({ t }: I18n, { code, args }: SpecDiagnostic) {
  if (!code.startsWith("syntax-")) return t(`spec-${code}`, args);
  return t("spec-syntax", { message: args.message ?? args.feature ?? args.key ?? code });
}

/** Clés permises à l'endroit du curseur, et cibles d'un `$ref`. */
async function complete(
  context: CompletionContext,
  isJson: boolean,
  transport: Transport,
  pointers: readonly string[],
): Promise<CompletionResult | null> {
  const { state, pos } = context;
  const word = context.matchBefore(/["'#$\w./~-]*/);
  if (!word || (word.from === word.to && !context.explicit)) return null;
  const { path, value } = (isJson ? jsonPlace : yamlPlace)(state, pos);
  const result = (options: Completion[]) =>
    options.length ? { from: word.from, options, validFor: /^["'#$\w./~-]*$/ } : null;
  if (value !== undefined) {
    if (value !== "$ref") return null;
    return result(pointers.map((at) => ({ label: `"#${at}"`, displayLabel: `#${at}` })));
  }
  // La version du document, écrite en tête, choisit la grammaire.
  const keys = await transport.specComplete(state.sliceDoc(0, 2000), path);
  if (context.aborted) return null;
  return result(
    keys.map(({ name, required }) => ({
      label: isJson ? JSON.stringify(name) : name,
      displayLabel: name,
      type: "property",
      boost: required ? 1 : 0,
      apply: isJson ? `${JSON.stringify(name)}: ` : `${name}: `,
    })),
  );
}

/** Éditeur d'une spécification : plan du document, texte et remarques en direct. */
export default function SpecEditor({
  collectionId,
  path,
  value,
  onChange,
}: {
  collectionId: string;
  path: string;
  value: string;
  onChange(value: string): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const view = useRef<EditorView>(null);
  const [report, setReport] = useState<SpecReport>({ diagnostics: [], outline: [] });
  const [filter, setFilter] = useState("");
  const isJson = value.trimStart().startsWith("{");
  const label = t("spec-editor", { path });

  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      transport.specCheck(collectionId, path, value).then(
        (next) => {
          if (live) setReport(next);
        },
        () => {},
      );
    }, PAUSE);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [transport, collectionId, path, value]);

  useEffect(() => {
    const editor = view.current;
    if (!editor) return;
    const { doc } = editor.state;
    const marks = report.diagnostics.map((found) => {
      const from = offsetOf(doc, found.line, found.column);
      const to = Math.max(from, doc.lineAt(from).to);
      return {
        from,
        to,
        severity: found.level as "error" | "warning" | "info",
        message: specMessage(i18n, found),
      };
    });
    editor.dispatch(setDiagnostics(editor.state, marks));
  }, [i18n, report, label]);

  // Une chaîne : l'éditeur n'est reconfiguré que si les composants changent.
  const components = report.outline
    .map((entry) => entry.pointer)
    .filter((pointer) => pointer.startsWith("/components/"))
    .join("\n");
  const language = useMemo(() => {
    const pointers = components.split("\n").filter(Boolean);
    const autocomplete = (context: CompletionContext) =>
      complete(context, isJson, transport, pointers);
    return isJson
      ? [json(), jsonLanguage.data.of({ autocomplete })]
      : [yaml(), yamlLanguage.data.of({ autocomplete })];
  }, [isJson, transport, components]);

  const go = (line: number) => {
    const editor = view.current;
    if (!editor) return;
    const anchor = offsetOf(editor.state.doc, line, 1);
    editor.dispatch({ selection: { anchor }, scrollIntoView: true });
    editor.focus();
  };
  const wanted = filter.trim().toLowerCase();
  const outline = report.outline.filter(({ name, detail }) =>
    `${name} ${detail ?? ""}`.toLowerCase().includes(wanted),
  );
  const groups = ["operation", "channel", "message", "schema"].map(
    (kind) => [kind, outline.filter((entry) => entry.kind === kind)] as const,
  );

  return (
    <Split id="specs" size={260}>
      <nav
        aria-label={t("spec-outline")}
        className="flex min-w-0 flex-1 flex-col gap-2 overflow-auto pr-3"
      >
        <input
          type="search"
          className="h-control shrink-0 rounded-md border border-border bg-bg px-2.5"
          aria-label={t("spec-outline-filter")}
          placeholder={t("spec-outline-filter")}
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        {groups.map(
          ([kind, entries]) =>
            entries.length > 0 && (
              <section key={kind}>
                <h3 className="font-semibold">{t(`spec-kind-${kind}`)}</h3>
                <ul>
                  {entries.map((entry) => (
                    <li key={entry.pointer}>
                      <button
                        type="button"
                        title={entry.detail ?? undefined}
                        className="flex w-full cursor-pointer items-center gap-2 rounded-md px-1.5 py-0.5 text-left hover:bg-bg-hover"
                        onClick={() => go(entry.line)}
                      >
                        {entry.method && <Method method={entry.method} />}
                        <span className="truncate">{entry.name}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            ),
        )}
      </nav>
      <Split id="specs-problems" size={140} sized="end" orientation="vertical">
        <div className="mb-2 ml-3 min-w-0 flex-1 rounded-md border border-border">
          <CodeEditor
            ref={view}
            value={value}
            label={label}
            language={language}
            extensions={lintGutter()}
            onChange={onChange}
          />
        </div>
        <div className="min-w-0 flex-1 overflow-auto pt-2 pl-3">
          <p role="status" className="text-fg-muted">
            {t("spec-diagnostics", { count: report.diagnostics.length })}
          </p>
          <ul aria-label={t("spec-diagnostics-list")}>
            {report.diagnostics.map((found, index) => (
              <li key={index}>
                <button
                  type="button"
                  className="flex w-full cursor-pointer gap-2 rounded-md px-1.5 py-0.5 text-left hover:bg-bg-hover"
                  onClick={() => go(found.line)}
                >
                  <span
                    className={
                      found.level === "error"
                        ? "text-danger"
                        : found.level === "warning"
                          ? "text-warning"
                          : "text-fg-muted"
                    }
                  >
                    {t(`spec-level-${found.level}`)}
                  </span>
                  <span className="text-fg-muted">{`${found.line}:${found.column}`}</span>
                  <span>{specMessage(i18n, found)}</span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      </Split>
    </Split>
  );
}
