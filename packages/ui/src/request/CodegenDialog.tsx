import { useEffect, useState } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Select } from "../ui/field";
import type { AnyRequestDraft } from "./model";

const GENERATORS = ["curl", "fetch", "python-requests"] as const;

/** « Copier comme… » : code généré pour la requête résolue (plan 23). */
export function CodegenDialog({
  collectionId,
  path,
  draft,
  onClose,
}: {
  collectionId: string;
  path: string;
  draft: AnyRequestDraft;
  onClose(): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [generator, setGenerator] = useState<string>(GENERATORS[0]);
  const [result, setResult] = useState<{ id: string; source?: string; error?: CoreError }>();
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    let live = true;
    transport
      .codegen(collectionId, path, draft, generator)
      .then((source) => live && setResult({ id: generator, source }))
      .catch((error: CoreError) => live && setResult({ id: generator, error }));
    return () => {
      live = false;
    };
  }, [transport, collectionId, path, draft, generator]);
  const shown = result?.id === generator ? result : undefined;

  return (
    <Dialog title={t("codegen-title")} className="w-[min(760px,92vw)]" onClose={onClose}>
      <Field label={t("codegen-generator")}>
        <Select
          value={generator}
          onChange={(e) => {
            setGenerator(e.target.value);
            setCopied(false);
          }}
        >
          {GENERATORS.map((id) => (
            <option key={id} value={id}>
              {t(`codegen-${id}`)}
            </option>
          ))}
        </Select>
      </Field>
      {!shown && (
        <p role="status" className="text-fg-muted">
          {t("codegen-loading")}
        </p>
      )}
      {shown?.error && (
        <p role="alert" className="text-danger">
          {i18n.error(shown.error)}
        </p>
      )}
      {shown?.source !== undefined && (
        <pre
          data-zone="output"
          tabIndex={0}
          className="min-h-0 overflow-auto rounded-md border border-border bg-bg p-3 font-output whitespace-pre-wrap"
        >
          {shown.source}
        </pre>
      )}
      <DialogActions>
        <Button onClick={onClose}>{t("diagnostics-close")}</Button>
        <Button
          variant="primary"
          disabled={shown?.source === undefined}
          onClick={() => {
            navigator.clipboard.writeText(shown?.source ?? "").then(
              () => setCopied(true),
              () => setCopied(false),
            );
          }}
        >
          {t(copied ? "codegen-copied" : "codegen-copy")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
