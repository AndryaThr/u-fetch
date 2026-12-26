import { useCallback, useState } from "react";
import type { IndexEntry } from "../bindings";
import { useApp } from "../context";
import type { AnyRequestDraft } from "../request/model";
import { useDraft } from "../request/useRequest";
import { Button } from "../ui/button";
import { Field, Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { useAnswer, useKept, useSettled } from "./hooks";

const INDENTS = ["2", "4", "8"] as const;

interface Choices {
  generator?: string;
  indent?: string;
  variables?: "resolved" | "placeholders";
}

/** Requête ouverte en cURL, JavaScript, Python… ; suit la frappe (plans 23 et 79). */
export function CodeSection({ collectionId, entry }: { collectionId: string; entry: IndexEntry }) {
  const { draft, loadError } = useDraft(collectionId, entry.id);
  if (!draft) return <ErrorText error={loadError} className="p-3" />;
  return <Code collectionId={collectionId} path={entry.path} draft={draft} />;
}

function Code({
  collectionId,
  path,
  draft,
}: {
  collectionId: string;
  path: string;
  draft: AnyRequestDraft;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [kept, keep] = useKept<Choices>("code");
  const { indent = "2", variables = "resolved" } = kept ?? {};
  const { value: generators = [], error: listError } = useAnswer(
    useCallback(
      () => transport.codegenGenerators(collectionId, path),
      [transport, collectionId, path],
    ),
  );
  // Le langage retenu peut manquer pour ce protocole : le premier de la liste le remplace.
  const generator = (generators.find(({ code }) => code === kept?.generator) ?? generators[0])
    ?.code;
  const settled = useSettled(draft, 200);
  const { value: source, error } = useAnswer(
    useCallback(
      async () =>
        generator
          ? transport.codegen(collectionId, path, settled, generator, {
              indent: Number(indent),
              variables,
            })
          : undefined,
      [transport, collectionId, path, settled, generator, indent, variables],
    ),
  );
  const [copied, setCopied] = useState<string>();
  const choose = (change: Choices) => keep({ ...kept, ...change });

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 p-3">
      <Field label={t("codegen-generator")}>
        <Select
          value={generator ?? ""}
          disabled={!generator}
          onChange={(e) => choose({ generator: e.target.value })}
        >
          {generators.map(({ code, label }) => (
            <option key={code} value={code}>
              {label ?? t(`codegen-${code}`)}
            </option>
          ))}
        </Select>
      </Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label={t("codegen-indent")}>
          <Select value={indent} onChange={(e) => choose({ indent: e.target.value })}>
            {INDENTS.map((value) => (
              <option key={value} value={value}>
                {t(`codegen-indent-${value}`)}
              </option>
            ))}
          </Select>
        </Field>
        <Field label={t("codegen-variables")}>
          <Select
            value={variables}
            onChange={(e) => choose({ variables: e.target.value as Choices["variables"] })}
          >
            <option value="resolved">{t("codegen-variables-resolved")}</option>
            <option value="placeholders">{t("codegen-variables-placeholders")}</option>
          </Select>
        </Field>
      </div>
      <ErrorText error={[listError, error]} />
      {source === undefined ? (
        !error &&
        !listError && (
          <p role="status" className="text-fg-muted">
            {t("codegen-loading")}
          </p>
        )
      ) : (
        <>
          <Button
            variant="primary"
            className="self-start"
            onClick={() =>
              navigator.clipboard.writeText(source).then(
                () => setCopied(source),
                () => setCopied(undefined),
              )
            }
          >
            {t(copied === source ? "codegen-copied" : "codegen-copy")}
          </Button>
          <pre
            data-zone="output"
            tabIndex={0}
            aria-label={t("panel-section-code")}
            className="min-h-0 overflow-auto rounded-md border border-border bg-bg p-3 font-output whitespace-pre-wrap select-text"
          >
            {source}
          </pre>
        </>
      )}
    </div>
  );
}
