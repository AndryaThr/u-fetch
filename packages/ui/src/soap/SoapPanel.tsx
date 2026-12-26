import { xml } from "@codemirror/lang-xml";
import { useEffect, useMemo, useState } from "react";
import type { CoreError, SoapDescription, SoapDiagnostic, SoapHint } from "../bindings";
import { useApp } from "../context";
import type { EditorPlace } from "../editor/marks";
import type { SoapDraft } from "../request/model";
import { TemplateEditor } from "../request/TemplateEditor";
import { Button } from "../ui/button";
import { Input, Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";
import { Services } from "./Services";
import { SoapOptions } from "./SoapOptions";

const TOOLS = ["services", "options"] as const;
type Tool = (typeof TOOLS)[number];

/** Langage XML de l'éditeur : complétion d'après le schéma de l'opération. */
export const xmlWith = (hints: readonly SoapHint[]) =>
  xml({
    elements: hints.map(({ name, doc, children, attributes, values }) => ({
      name,
      children,
      attributes,
      textContent: values,
      completion: doc ? { info: doc } : undefined,
    })),
  });

/** Onglet Enveloppe d'une requête SOAP (plan 46), guidé par le WSDL s'il y en a un. */
export default function SoapPanel({
  collectionId,
  path,
  draft,
  onChange,
}: {
  collectionId: string;
  path: string;
  draft: SoapDraft;
  onChange(patch: Partial<SoapDraft>): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const wsdl = draft.wsdl?.trim() ?? "";
  const { busy, error, run } = useTask();
  const [read, setRead] = useState<{
    wsdl: string;
    description?: SoapDescription;
    error?: CoreError;
  }>();
  const [checked, setChecked] = useState<{
    diagnostics: readonly SoapDiagnostic[];
    hints: readonly SoapHint[];
  }>({ diagnostics: [], hints: [] });
  const [tool, setTool] = useState<Tool>();
  const [optional, setOptional] = useState(false);
  const [focus, setFocus] = useState<EditorPlace>();

  useEffect(() => {
    if (!wsdl) return;
    let live = true;
    transport
      .soapDescribe(collectionId, wsdl)
      .then((description) => live && setRead({ wsdl, description }))
      .catch((error: CoreError) => live && setRead({ wsdl, error }));
    return () => {
      live = false;
    };
  }, [transport, collectionId, wsdl]);
  const { description, error: unread } = read && read.wsdl === wsdl ? read : {};

  // Écarts et propositions du cœur, recalculés après chaque pause de frappe.
  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      Promise.all([
        transport.soapValidate(collectionId, path, draft),
        transport.soapHints(collectionId, path, draft),
      ])
        .then(([diagnostics, hints]) => {
          if (!live) return;
          setChecked((before) => ({
            diagnostics,
            // Mêmes propositions : l'éditeur garde son langage.
            hints: JSON.stringify(before.hints) === JSON.stringify(hints) ? before.hints : hints,
          }));
        })
        .catch(() => live && setChecked({ diagnostics: [], hints: [] }));
    }, 250);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [transport, collectionId, path, draft]);
  const { diagnostics, hints } = checked;
  const language = useMemo(() => xmlWith(hints), [hints]);
  const marks = useMemo(
    () =>
      diagnostics.map(({ line, column, code, args }) => ({
        line,
        column,
        message: i18n.error({ code, args }),
      })),
    [diagnostics, i18n],
  );

  const status = () => {
    if (!wsdl) return t("soap-wsdl-none");
    if (unread) return "";
    if (!description) return t("soap-wsdl-loading");
    if (!draft.soap?.operation) return t("soap-operation-choose");
    return t(diagnostics.length === 0 ? "soap-valid" : "soap-invalid", {
      operation: draft.soap.operation,
      count: diagnostics.length,
    });
  };

  return (
    <>
      <div className="flex flex-wrap items-center gap-2 border-b border-border p-2">
        <Select
          aria-label={t("request-soap-version")}
          value={draft.soapVersion}
          onChange={(e) => onChange({ soapVersion: e.target.value as SoapDraft["soapVersion"] })}
        >
          <option value="1.1">{"SOAP 1.1"}</option>
          <option value="1.2">{"SOAP 1.2"}</option>
        </Select>
        <Input
          className="min-w-32 flex-1"
          aria-label={t("request-soap-action")}
          placeholder={t("request-soap-action")}
          value={draft.action ?? ""}
          onChange={(e) => onChange({ action: e.target.value || undefined })}
        />
        {/* Écrit à la sortie du champ : chaque lettre lancerait la lecture d'un fichier. */}
        <Input
          key={wsdl}
          className="min-w-32 flex-1"
          aria-label={t("soap-wsdl")}
          title={t("soap-wsdl")}
          placeholder={t("soap-wsdl-placeholder")}
          spellCheck={false}
          defaultValue={wsdl}
          onBlur={(e) => {
            const next = e.target.value.trim();
            if (next !== wsdl) onChange({ wsdl: next || undefined });
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.ctrlKey) e.currentTarget.blur();
          }}
        />
        {TOOLS.map((name) => (
          <Button
            key={name}
            aria-pressed={tool === name}
            disabled={name === "services" && !description}
            onClick={() => setTool(tool === name ? undefined : name)}
          >
            {t(`soap-tool-${name}`)}
          </Button>
        ))}
        <Button
          disabled={busy || !draft.envelope.trim()}
          onClick={() =>
            void run(async () => onChange({ envelope: await transport.xmlFormat(draft.envelope) }))
          }
        >
          {t("soap-format")}
        </Button>
        {description && draft.soap?.operation && (
          <>
            <Button
              disabled={busy}
              title={t("soap-generate-hint")}
              onClick={() =>
                void run(async () =>
                  onChange({
                    envelope: await transport.soapGenerate(collectionId, path, draft, optional),
                  }),
                )
              }
            >
              {t("soap-generate")}
            </Button>
            <label className="flex items-center gap-1.5">
              <input
                type="checkbox"
                checked={optional}
                onChange={(e) => setOptional(e.target.checked)}
              />
              {t("soap-generate-optional")}
            </label>
          </>
        )}
        <p role="status" className="w-full text-fg-muted">
          {status()}
        </p>
        <ErrorText error={[unread, error]} />
      </div>
      {tool && (tool === "options" || description) && (
        <section
          aria-label={t(`soap-tool-${tool}`)}
          className="min-h-32 flex-2 overflow-auto border-b border-border"
        >
          {tool === "options" && <SoapOptions draft={draft} onChange={onChange} />}
          {tool === "services" && description && (
            <Services
              description={description}
              chosen={draft.soap}
              onChoose={(service, port, operation) =>
                onChange({
                  url: draft.url || port.address,
                  soapVersion: port.version as SoapDraft["soapVersion"],
                  action: operation.action || undefined,
                  soap: {
                    ...draft.soap,
                    service: service.name,
                    port: port.name,
                    operation: operation.name,
                  },
                })
              }
            />
          )}
        </section>
      )}
      <div className="min-h-24 flex-3">
        <TemplateEditor
          collectionId={collectionId}
          path={path}
          label={t("request-soap-envelope")}
          language={language}
          marks={marks}
          focus={focus}
          value={draft.envelope}
          onChange={(envelope) => onChange({ envelope })}
        />
      </div>
      {diagnostics.length > 0 && (
        <ul
          aria-label={t("soap-diagnostics")}
          className="max-h-32 shrink-0 overflow-auto border-t border-border p-3"
        >
          {diagnostics.map(({ line, column, element }, index) => (
            <li key={index}>
              <button
                type="button"
                className="cursor-pointer text-accent hover:underline"
                onClick={() => setFocus({ line, column })}
              >
                {`${line}:${column}`}
              </button>{" "}
              {element && <code className="font-editor">{`<${element}> `}</code>}
              {marks[index]?.message}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
