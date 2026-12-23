import { buildSchema } from "graphql";
import { useEffect, useEffectEvent, useMemo, useState } from "react";
import type { CoreError, GraphqlDiagnostic, GraphqlParts } from "../bindings";
import { useApp } from "../context";
import type { EditorMark, EditorPlace } from "../editor/marks";
import { createSignal, useSignal } from "../reactive";
import { GRAPHQL_TRANSPORTS, type GraphqlDraft, type GraphqlTransport } from "../request/model";
import { TemplateEditor } from "../request/TemplateEditor";
import { Button } from "../ui/button";
import { Input, Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { Builder } from "./Builder";
import { Explorer } from "./Explorer";
import { GraphqlOptions } from "./GraphqlOptions";
import { GraphqlEditor } from "./GraphqlEditor";

/** Schémas (SDL) déjà chargés : ils passent une fois à l'UI et survivent au changement d'onglet. */
const [schemas, setSchemas] = createSignal<Readonly<Record<string, string>>>({});
const remember = (key: string, sdl: string) => setSchemas((known) => ({ ...known, [key]: sdl }));
const TOOLS = ["builder", "explorer", "options"] as const;
type Tool = (typeof TOOLS)[number];
const ignore = () => {};
const link =
  "cursor-pointer text-accent hover:underline disabled:cursor-default disabled:no-underline";

/**
 * Onglet Requête d'une requête GraphQL (plan 20), chargé à la demande : requête,
 * variables, schéma (fichier ou introspection), diagnostics du cœur avant l'envoi
 * et erreurs de la réponse reliées à leur position.
 */
export default function GraphqlPanel({
  collectionId,
  path,
  draft,
  answeredId,
  onChange,
}: {
  collectionId: string;
  path: string;
  draft: GraphqlDraft;
  /** Envoi dont la réponse est complète. */
  answeredId?: number;
  onChange(patch: Partial<GraphqlDraft>): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const file = draft.schema?.trim() ?? "";
  const keyOf = (schemaPath: string) => [collectionId, path, schemaPath].join("\n");
  const key = keyOf(file);
  const sdl = useSignal(schemas)[key];
  const [requested, setRequested] = useState<string>();
  const [failure, setFailure] = useState<{ key: string; error: CoreError }>();
  const [saved, setSaved] = useState<string>();
  const [diagnostics, setDiagnostics] = useState<readonly GraphqlDiagnostic[]>([]);
  const [answer, setAnswer] = useState<{ id: number; parts: GraphqlParts | null }>();
  const [tool, setTool] = useState<Tool>();
  const [focus, setFocus] = useState<EditorPlace>();

  const { schema, invalid } = useMemo(() => {
    if (!sdl) return {};
    try {
      return { schema: buildSchema(sdl, { assumeValidSDL: true }) };
    } catch (reason) {
      return { invalid: reason instanceof Error ? reason.message : String(reason) };
    }
  }, [sdl]);

  const load = () =>
    transport
      .graphqlSchema(collectionId, path, draft)
      .then((text) => remember(key, text))
      .catch((error: CoreError) => setFailure({ key, error }))
      .finally(() => setRequested((current) => (current === key ? undefined : current)));
  const failed = failure?.key === key ? failure.error : undefined;
  // Un schéma de fichier (local, sans réseau) se charge tout seul ; l'introspection
  // n'est lancée que sur demande.
  const loadFile = useEffectEvent(() => {
    if (file && !sdl) void load();
  });
  useEffect(() => loadFile(), [key]);
  const loading = requested === key || (file !== "" && !sdl && !failed);
  const reload = () => {
    setFailure(undefined);
    setRequested(key);
    void load();
  };

  const saveSchema = () => {
    if (!sdl) return;
    setFailure(undefined);
    transport
      .graphqlSaveSchema(collectionId, draft.name || "schema", sdl)
      .then((schemaPath) => {
        remember(keyOf(schemaPath), sdl);
        onChange({ schema: schemaPath });
        setSaved(schemaPath);
      })
      .catch((error: CoreError) => setFailure({ key, error }));
  };

  // Diagnostics du cœur, recalculés après chaque pause de frappe.
  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      transport
        .graphqlValidate(collectionId, path, draft, sdl ?? null)
        .then((list) => live && setDiagnostics(list))
        .catch(ignore);
    }, 250);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [transport, collectionId, path, draft, sdl]);

  useEffect(() => {
    if (answeredId === undefined) return;
    let live = true;
    transport
      .responseGraphql(answeredId)
      .catch(() => null)
      .then((parts) => live && setAnswer({ id: answeredId, parts }));
    return () => {
      live = false;
    };
  }, [transport, answeredId]);
  const parts = answer && answer.id === answeredId ? answer.parts : null;

  const marks = useMemo(
    (): EditorMark[] => [
      ...diagnostics.filter((d) => d.source === "query"),
      ...(parts?.errors ?? []).flatMap(({ message, locations }) =>
        locations.map(([line, column]) => ({ line, column, message })),
      ),
    ],
    [diagnostics, parts],
  );
  const editBody = (patch: Partial<GraphqlDraft["graphql"]>) =>
    onChange({ graphql: { ...draft.graphql, ...patch } });
  const status = () => {
    if (loading) return t("graphql-schema-loading");
    if (!schema) return t("graphql-schema-none");
    return t(diagnostics.length === 0 ? "graphql-valid" : "graphql-schema-ready");
  };

  return (
    <>
      <div className="flex flex-wrap items-center gap-2 border-b border-border p-2">
        <Select
          aria-label={t("graphql-transport")}
          title={t("graphql-transport")}
          value={draft.transport ?? "post"}
          onChange={(e) => onChange({ transport: e.target.value as GraphqlTransport })}
        >
          {GRAPHQL_TRANSPORTS.map((name) => (
            <option key={name} value={name}>
              {t(`graphql-transport-${name}`)}
            </option>
          ))}
        </Select>
        <Input
          className="min-w-32 flex-1"
          aria-label={t("graphql-operation")}
          placeholder={t("graphql-operation")}
          spellCheck={false}
          value={draft.operationName ?? ""}
          onChange={(e) => onChange({ operationName: e.target.value || undefined })}
        />
        {/* Écrit à la sortie du champ : chaque lettre lancerait la lecture d'un fichier. */}
        <Input
          key={file}
          className="min-w-32 flex-1"
          aria-label={t("graphql-schema-file")}
          title={t("graphql-schema-file")}
          placeholder={t("graphql-schema-placeholder")}
          spellCheck={false}
          defaultValue={file}
          onBlur={(e) => {
            const next = e.target.value.trim();
            if (next !== file) onChange({ schema: next || undefined });
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.ctrlKey) e.currentTarget.blur();
          }}
        />
        <Button disabled={loading} onClick={reload}>
          {t(file ? "graphql-schema-reload" : "graphql-introspect")}
        </Button>
        {sdl && !file && <Button onClick={saveSchema}>{t("graphql-schema-save")}</Button>}
        {TOOLS.map((name) => (
          <Button
            key={name}
            aria-pressed={tool === name}
            disabled={name !== "options" && !schema}
            onClick={() => setTool(tool === name ? undefined : name)}
          >
            {t(`graphql-tool-${name}`)}
          </Button>
        ))}
        <p role="status" className="w-full text-fg-muted">
          {status()}
          {saved && saved === file && ` ${t("graphql-schema-saved", { path: saved })}`}
        </p>
        <ErrorText error={failed} />
        {invalid && (
          <p role="alert" className="text-danger">
            {t("graphql-schema-invalid", { message: invalid })}
          </p>
        )}
      </div>
      {tool && (tool === "options" || schema) && (
        <section
          aria-label={t(`graphql-tool-${tool}`)}
          className="min-h-32 flex-2 overflow-auto border-b border-border"
        >
          {tool === "options" && <GraphqlOptions draft={draft} onChange={onChange} />}
          {tool === "explorer" && schema && <Explorer schema={schema} />}
          {tool === "builder" && schema && sdl && (
            <Builder
              sdl={sdl}
              schema={schema}
              query={draft.graphql.query}
              operation={draft.operationName}
              onChange={(query) => editBody({ query })}
            />
          )}
        </section>
      )}
      <div className="min-h-24 flex-2">
        <GraphqlEditor
          label={t("graphql-query")}
          value={draft.graphql.query}
          schema={schema}
          marks={marks}
          focus={focus}
          onChange={(query) => editBody({ query })}
        />
      </div>
      <h2 className="border-y border-border px-3 py-1.5 text-fg-muted">{t("graphql-variables")}</h2>
      <div className="min-h-16 flex-1">
        <TemplateEditor
          collectionId={collectionId}
          path={path}
          label={t("graphql-variables")}
          language="json"
          value={draft.graphql.variables ?? ""}
          onChange={(variables) => editBody({ variables: variables || undefined })}
        />
      </div>
      {diagnostics.length > 0 && (
        <ul
          aria-label={t("graphql-diagnostics")}
          className="max-h-32 shrink-0 overflow-auto border-t border-border p-3"
        >
          {diagnostics.map((d, index) => (
            <li key={index}>
              <button
                type="button"
                className={link}
                disabled={d.source !== "query"}
                onClick={() => setFocus({ line: d.line, column: d.column })}
              >
                {t(`graphql-source-${d.source}`)} {d.line}:{d.column}
              </button>{" "}
              {d.message}
            </li>
          ))}
        </ul>
      )}
      {parts && (parts.partial || parts.errors.length > 0) && (
        <section
          aria-label={t("graphql-response-errors")}
          className="max-h-32 shrink-0 overflow-auto border-t border-border p-3"
        >
          {parts.partial && <p className="text-warning">{t("graphql-partial")}</p>}
          <ul>
            {parts.errors.map((e, index) => (
              <li key={index}>
                {e.locations.map(([line, column]) => (
                  <button
                    key={`${line}:${column}`}
                    type="button"
                    className={link}
                    aria-label={t("graphql-goto", { line, column })}
                    onClick={() => setFocus({ line, column })}
                  >
                    {line}:{column}
                  </button>
                ))}{" "}
                {e.message}
                {e.path.length > 0 && (
                  <code className="font-editor text-fg-muted"> {e.path.join(".")}</code>
                )}
              </li>
            ))}
          </ul>
        </section>
      )}
    </>
  );
}
