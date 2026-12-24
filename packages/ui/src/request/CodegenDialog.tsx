import { useEffect, useState } from "react";
import type { CodegenGenerator, CodegenOptions, CoreError } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Select } from "../ui/field";
import type { AnyRequestDraft } from "./model";

const INDENTS = ["2", "4", "8"] as const;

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
  const [generators, setGenerators] = useState<CodegenGenerator[]>([]);
  const [generator, setGenerator] = useState("");
  const [indent, setIndent] = useState("2");
  const [variables, setVariables] = useState<"resolved" | "placeholders">("resolved");
  const [listFailed, setListFailed] = useState(false);
  const [result, setResult] = useState<{ key: string; source?: string; error?: CoreError }>();
  const [copied, setCopied] = useState(false);
  const key = generator + ":" + indent + ":" + variables;

  useEffect(() => {
    let live = true;
    transport
      .codegenGenerators(collectionId, path)
      .then((list) => {
        if (!live) return;
        setGenerators(list);
        setGenerator((current) =>
          list.some(({ code }) => code === current) ? current : (list[0]?.code ?? ""),
        );
      })
      .catch(() => {
        if (live) setListFailed(true);
      });
    return () => {
      live = false;
    };
  }, [transport, collectionId, path]);

  useEffect(() => {
    if (!generator) return;
    let live = true;
    const options: CodegenOptions = { indent: Number(indent), variables };
    transport
      .codegen(collectionId, path, draft, generator, options)
      .then((source) => live && setResult({ key, source }))
      .catch((error: CoreError) => live && setResult({ key, error }));
    return () => {
      live = false;
    };
  }, [transport, collectionId, path, draft, generator, indent, variables, key]);
  const shown = result?.key === key ? result : undefined;

  return (
    <Dialog title={t("codegen-title")} className="w-[min(760px,92vw)]" onClose={onClose}>
      <Field label={t("codegen-generator")}>
        <Select
          value={generator}
          disabled={generators.length === 0}
          onChange={(e) => {
            setGenerator(e.target.value);
            setCopied(false);
          }}
        >
          {generators.map(({ code, label }) => (
            <option key={code} value={code}>
              {label ?? t("codegen-" + code)}
            </option>
          ))}
        </Select>
      </Field>
      <div className="flex gap-3">
        <Field label={t("codegen-indent")}>
          <Select
            value={indent}
            onChange={(e) => {
              setIndent(e.target.value);
              setCopied(false);
            }}
          >
            {INDENTS.map((value) => (
              <option key={value} value={value}>
                {t("codegen-indent-" + value)}
              </option>
            ))}
          </Select>
        </Field>
        <Field label={t("codegen-variables")}>
          <Select
            value={variables}
            onChange={(e) => {
              setVariables(e.target.value as "resolved" | "placeholders");
              setCopied(false);
            }}
          >
            <option value="resolved">{t("codegen-variables-resolved")}</option>
            <option value="placeholders">{t("codegen-variables-placeholders")}</option>
          </Select>
        </Field>
      </div>
      {listFailed && (
        <p role="alert" className="text-danger">
          {t("codegen-list-failed")}
        </p>
      )}
      {!shown && generator !== "" && (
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
