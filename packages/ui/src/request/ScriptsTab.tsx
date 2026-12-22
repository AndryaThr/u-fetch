import { useState } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { CodeEditor } from "./CodeEditor";
import type { ScriptsDraft } from "./model";

const PHASES = [
  ["preRequest", "scripts-pre-request", "scripts-pre-hint"],
  ["postResponse", "scripts-post-response", "scripts-post-hint"],
] as const;

/** Scripts pre-request et post-response, et approbation de la collection (plan 26). */
export function ScriptsTab({
  collectionId,
  scripts = {},
  onChange,
}: {
  collectionId: string;
  scripts?: ScriptsDraft;
  onChange(scripts: ScriptsDraft): void;
}) {
  const { i18n, transport, collections } = useApp();
  const { t } = i18n;
  const [error, setError] = useState<CoreError>();
  const trusted = useSignal(collections.list).find((c) => c.id === collectionId)?.trusted;
  const approve = () =>
    transport
      .collectionTrust(collectionId, true)
      .then(() => collections.refresh())
      .catch((reason: CoreError) => setError(reason));
  return (
    <>
      {trusted === false && (
        <div className="flex flex-wrap items-center gap-3 border-b border-border p-3">
          <p className="flex-1 text-warning">{t("scripts-untrusted")}</p>
          <Button onClick={() => void approve()}>{t("scripts-approve")}</Button>
        </div>
      )}
      {error && (
        <p role="alert" className="p-3 text-danger">
          {i18n.error(error)}
        </p>
      )}
      {PHASES.map(([key, title, hint]) => (
        <section key={key} className="flex min-h-24 flex-1 flex-col">
          <h2 className="px-3 py-1.5 text-fg-muted" title={t(hint)}>
            {t(title)}
          </h2>
          <div className="min-h-0 flex-1 border-y border-border">
            <CodeEditor
              label={t(title)}
              language="javascript"
              value={scripts[key] ?? ""}
              onChange={(code) => onChange({ ...scripts, [key]: code })}
            />
          </div>
        </section>
      ))}
    </>
  );
}
