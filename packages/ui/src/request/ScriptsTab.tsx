import { useMemo, useState } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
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
}: {
  collectionId: string;
  scripts?: ScriptsDraft;
  /** `undefined` : plus aucun script ni dialecte à écrire. */
  onChange(scripts: ScriptsDraft | undefined): void;
}) {
  const { i18n, transport, collections } = useApp();
  const { t } = i18n;
  const [error, setError] = useState<CoreError>();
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
  return (
    <>
      {trusted === false && (
        <div className="flex flex-wrap items-center gap-3 border-b border-border p-3">
          <p className="flex-1 text-warning">{t("scripts-untrusted")}</p>
          <Button onClick={() => void approve()}>{t("scripts-approve")}</Button>
          <ErrorText error={error} />
        </div>
      )}
      <label className="flex items-center gap-2 border-b border-border p-2 text-fg-muted">
        {t("scripts-dialect")}
        <Select
          value={dialect}
          onChange={(e) => set("dialect", e.target.value === DEFAULT_DIALECT ? "" : e.target.value)}
        >
          {DIALECTS.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </Select>
      </label>
      {PHASES.map(([key, title, hint]) => (
        <section key={key} className="flex min-h-24 flex-1 flex-col">
          <h2 className="px-3 py-1.5 text-fg-muted" title={t(hint)}>
            {t(title)}
          </h2>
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
