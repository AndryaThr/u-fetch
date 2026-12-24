import { useMemo, useState } from "react";
import type { CoreError, ScriptNote } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { CodeEditor } from "./CodeEditor";
import type { ScriptsDraft } from "./model";
import { scriptExtensions } from "./scriptTools";

const PHASES = [
  ["preRequest", "scripts-pre-request", "scripts-pre-hint"],
  ["postResponse", "scripts-post-response", "scripts-post-hint"],
] as const;
const DEFAULT_DIALECT = "pm";
const DIALECTS = [DEFAULT_DIALECT, "insomnia", "bru", "jetbrains"] as const;

/** Scripts pre-request et post-response, et approbation de la collection (plan 26). */
export function ScriptsTab({
  collectionId,
  scripts = {},
  onChange,
  onBlame,
}: {
  collectionId: string;
  scripts?: ScriptsDraft;
  /** `undefined` : plus aucun script ni dialecte à écrire. */
  onChange(scripts: ScriptsDraft | undefined): void;
  /** Historique du champ `scripts.<phase>` (assertions et scripts). */
  onBlame?(path: string): void;
}) {
  const { i18n, transport, collections } = useApp();
  const { t } = i18n;
  const [error, setError] = useState<CoreError>();
  const [converted, setConverted] = useState<ScriptNote[]>();
  const trusted = useSignal(collections.list).find((c) => c.id === collectionId)?.trusted;
  const dialect = scripts.dialect ?? DEFAULT_DIALECT;
  const extensions = useMemo(
    () => scriptExtensions((code) => transport.scriptLint(code, dialect)),
    [transport, dialect],
  );
  const approve = () =>
    transport
      .collectionTrust(collectionId, true)
      .then(() => collections.refresh())
      .catch((reason: CoreError) => setError(reason));
  const set = (key: "preRequest" | "postResponse" | "dialect", value: string) => {
    const next = { ...scripts, [key]: value };
    if (value === "") delete next[key];
    onChange(Object.keys(next).length > 0 ? next : undefined);
  };
  // Jamais implicite : les scripts gardent leur dialecte tant qu'on ne demande rien.
  const convert = async () => {
    const next = { ...scripts, dialect: DEFAULT_DIALECT };
    const notes: ScriptNote[] = [];
    try {
      for (const [key] of PHASES) {
        const code = scripts[key];
        if (!code) continue;
        const result = await transport.scriptConvert(code, dialect, DEFAULT_DIALECT);
        next[key] = result.code;
        notes.push(...result.notes);
      }
    } catch (reason) {
      setError(reason as CoreError);
      return;
    }
    setConverted(notes);
    // Un script illisible reste tel quel : son dialecte aussi.
    if (notes.every((note) => note.expression)) onChange(next);
  };
  return (
    <>
      {trusted === false && (
        <div className="flex flex-wrap items-center gap-3 border-b border-border p-3">
          <p className="flex-1 text-warning">{t("scripts-untrusted")}</p>
          <Button onClick={() => void approve()}>{t("scripts-approve")}</Button>
        </div>
      )}
      <ErrorText error={error} />
      <div className="flex flex-wrap items-center gap-3 border-b border-border p-2">
        <label className="flex items-center gap-2 text-fg-muted">
          {t("scripts-dialect")}
          <Select
            value={dialect}
            onChange={(e) =>
              set("dialect", e.target.value === DEFAULT_DIALECT ? "" : e.target.value)
            }
          >
            {DIALECTS.map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </Select>
        </label>
        {dialect !== DEFAULT_DIALECT && (scripts.preRequest || scripts.postResponse) && (
          <Button onClick={() => void convert()}>{t("scripts-convert")}</Button>
        )}
        <div role="status" className="empty:hidden">
          {converted && <ConvertedNotes notes={converted} />}
        </div>
      </div>
      {PHASES.map(([key, title, hint]) => (
        <section key={key} className="flex min-h-24 flex-1 flex-col">
          <div className="flex items-center gap-1 px-3">
            <h2 className="flex-1 py-1.5 text-fg-muted" title={t(hint)}>
              {t(title)}
            </h2>
            {onBlame && (
              <Button
                variant="ghost"
                size="icon"
                aria-label={`${t("git-blame-field")} ${t(title)}`}
                title={t("git-blame-field")}
                onClick={() => onBlame(`scripts.${key}`)}
              >
                <Icon name="app.history" />
              </Button>
            )}
          </div>
          <div className="min-h-0 flex-1 border-y border-border">
            <CodeEditor
              // Les aides se lisent à la création : un autre dialecte, un autre éditeur.
              key={dialect}
              label={t(title)}
              language="javascript"
              value={scripts[key] ?? ""}
              extensions={extensions}
              onChange={(code) => set(key, code)}
            />
          </div>
        </section>
      ))}
    </>
  );
}

function ConvertedNotes({ notes }: { notes: ScriptNote[] }) {
  const { t } = useApp().i18n;
  if (notes.length === 0) return t("scripts-converted");
  return (
    <>
      <p>{t("scripts-convert-left")}</p>
      <ul className="list-disc pl-5">
        {notes.map(({ expression, line }, index) => (
          <li key={index}>
            {expression
              ? t("scripts-convert-line", { line, code: expression })
              : t("scripts-convert-unread", { line })}
          </li>
        ))}
      </ul>
    </>
  );
}
