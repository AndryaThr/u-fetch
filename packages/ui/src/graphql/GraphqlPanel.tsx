import { buildSchema, type GraphQLSchema } from "graphql";
import { createEffect, createMemo, createSignal, For, on, onCleanup, Show } from "solid-js";
import type { CoreError, GraphqlDiagnostic, GraphqlParts } from "../bindings";
import { useApp } from "../context";
import { CodeEditor } from "../request/CodeEditor";
import type { GraphqlDraft } from "../request/model";
import { GraphqlEditor, type QueryMark } from "./GraphqlEditor";

/** Transports P1 et la méthode HTTP affichée. */
const TRANSPORTS = [
  ["post", "POST"],
  ["get", "GET"],
] as const;

type DraftPatch = Partial<GraphqlDraft>;
type BodyPatch = Partial<GraphqlDraft["graphql"]>;

/** SDL déjà chargés : le schéma passe une fois à l'UI puis reste en cache. */
const schemaCache = new Map<string, string>();

/**
 * Onglet Query d'une requête GraphQL (plan 20), chargé à la demande : requête,
 * variables, schéma (fichier ou introspection), diagnostics du cœur avant l'envoi
 * et erreurs de la réponse reliées à leur position.
 */
export default function GraphqlPanel(props: {
  collectionId: string;
  path: string;
  draft: GraphqlDraft;
  execId?: number;
  done: boolean;
  onChange(draft: GraphqlDraft): void;
}) {
  const { i18n, transport } = useApp();
  const { t, error } = i18n;
  const [sdl, setSdl] = createSignal<string>();
  const [schemaError, setSchemaError] = createSignal<CoreError | string>();
  const [loading, setLoading] = createSignal(false);
  const [diagnostics, setDiagnostics] = createSignal<GraphqlDiagnostic[]>([]);
  const [parts, setParts] = createSignal<GraphqlParts | null>(null);
  const [focus, setFocus] = createSignal<{ line: number; column: number; seq: number }>();
  const [notice, setNotice] = createSignal<string>();
  let focusSeq = 0;

  const keyFor = (schemaPath: string) => [props.collectionId, props.path, schemaPath].join("\n");
  const cacheKey = () => keyFor(props.draft.schema?.trim() || "introspection");
  const schema = createMemo<GraphQLSchema | undefined>(() => {
    const text = sdl();
    if (!text) return undefined;
    try {
      return buildSchema(text, { assumeValidSDL: true });
    } catch (reason) {
      setSchemaError(reason instanceof Error ? reason.message : String(reason));
      return undefined;
    }
  });

  const loadSchema = () => {
    setLoading(true);
    setSchemaError(undefined);
    transport
      .graphqlSchema(props.collectionId, props.path, props.draft)
      .then((text) => {
        schemaCache.set(cacheKey(), text);
        setSdl(text);
      })
      .catch((reason: CoreError) => setSchemaError(reason))
      .finally(() => setLoading(false));
  };
  // Un schéma de fichier (local, sans réseau) se charge tout seul ; l'introspection
  // n'est lancée que sur demande.
  createEffect(
    on(cacheKey, (key) => {
      const cached = schemaCache.get(key);
      setSdl(cached);
      if (!cached && props.draft.schema?.trim()) loadSchema();
    }),
  );
  const saveSchema = () => {
    const text = sdl();
    if (!text) return;
    transport
      .graphqlSaveSchema(props.collectionId, props.draft.name || "schema", text)
      .then((path) => {
        schemaCache.set(keyFor(path), text);
        props.onChange({ ...props.draft, schema: path });
        setNotice(t("graphql-schema-saved", { path }));
      })
      .catch((reason: CoreError) => setSchemaError(reason));
  };

  // Diagnostics du cœur, recalculés après chaque pause de frappe.
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;
  createEffect(() => {
    const draft = props.draft;
    const text = sdl() ?? null;
    const current = ++seq;
    if (timer !== undefined) clearTimeout(timer);
    timer = setTimeout(() => {
      transport
        .graphqlValidate(props.collectionId, props.path, draft, text)
        .then((list) => {
          if (current === seq) setDiagnostics(list);
        })
        .catch(() => {});
    }, 250);
  });
  onCleanup(() => {
    if (timer !== undefined) clearTimeout(timer);
    seq += 1;
  });

  // Erreurs de la réponse, avec leur position dans la requête envoyée.
  createEffect(() => {
    const id = props.execId;
    if (!props.done || id === undefined) {
      setParts(null);
      return;
    }
    transport
      .responseGraphql(id)
      .then(setParts)
      .catch(() => setParts(null));
  });

  const queryMarks = (): QueryMark[] => [
    ...diagnostics()
      .filter((d) => d.source === "query")
      .map((d) => ({
        line: d.line,
        column: d.column,
        endLine: d.endLine,
        endColumn: d.endColumn,
        message: d.message,
      })),
    ...(parts()?.errors ?? []).flatMap((e) =>
      e.locations.map(([line, column]) => ({ line, column, message: e.message })),
    ),
  ];
  const otherDiagnostics = () => diagnostics().filter((d) => d.source !== "query");
  const goTo = (line: number, column: number) => setFocus({ line, column, seq: ++focusSeq });
  const edit = (patch: DraftPatch) => props.onChange({ ...props.draft, ...patch });
  const editBody = (patch: BodyPatch) => edit({ graphql: { ...props.draft.graphql, ...patch } });

  return (
    <div class="uf-graphql">
      <div class="uf-graphql-fields">
        <label class="uf-request-field">
          <span>{t("graphql-transport")}</span>
          <select
            value={props.draft.transport ?? "post"}
            onChange={(e) => edit({ transport: e.currentTarget.value as "post" | "get" })}
          >
            <For each={TRANSPORTS}>
              {([value, method]) => <option value={value}>{method}</option>}
            </For>
          </select>
        </label>
        <label class="uf-request-field">
          <span>{t("graphql-operation")}</span>
          <input
            type="text"
            spellcheck={false}
            value={props.draft.operationName ?? ""}
            onInput={(e) => edit({ operationName: e.currentTarget.value || undefined })}
          />
        </label>
        <label class="uf-request-field">
          <span>{t("graphql-schema-file")}</span>
          <input
            type="text"
            spellcheck={false}
            placeholder={t("graphql-schema-placeholder")}
            value={props.draft.schema ?? ""}
            onChange={(e) => edit({ schema: e.currentTarget.value.trim() || undefined })}
          />
        </label>
        <button type="button" disabled={loading()} onClick={loadSchema}>
          {props.draft.schema?.trim() ? t("graphql-schema-reload") : t("graphql-introspect")}
        </button>
        <Show when={sdl() && !props.draft.schema?.trim()}>
          <button type="button" onClick={saveSchema}>
            {t("graphql-schema-save")}
          </button>
        </Show>
      </div>
      <p class="uf-muted" role="status">
        {loading()
          ? t("graphql-schema-loading")
          : schema()
            ? t("graphql-schema-ready")
            : t("graphql-schema-none")}
      </p>
      <Show when={notice()}>{(text) => <p role="status">{text()}</p>}</Show>
      <Show when={schemaError()}>
        {(reason) => (
          <p class="uf-error" role="alert">
            {typeof reason() === "string"
              ? t("graphql-schema-invalid", { message: reason() as string })
              : error(reason() as CoreError)}
          </p>
        )}
      </Show>
      <div class="uf-body-editor">
        <GraphqlEditor
          value={props.draft.graphql.query}
          label={t("graphql-query")}
          schema={schema()}
          marks={queryMarks()}
          focus={focus()}
          onChange={(query) => editBody({ query })}
        />
      </div>
      <h3>{t("graphql-variables")}</h3>
      <div class="uf-body-editor uf-graphql-variables">
        <CodeEditor
          value={props.draft.graphql.variables ?? ""}
          language="json"
          label={t("graphql-variables")}
          onChange={(variables) => editBody({ variables: variables || undefined })}
        />
      </div>
      <Show when={diagnostics().length > 0}>
        <ul class="uf-graphql-diagnostics" aria-label={t("graphql-diagnostics")}>
          <For each={diagnostics()}>
            {(d) => (
              <li>
                <button
                  type="button"
                  class="uf-link"
                  disabled={d.source !== "query"}
                  onClick={() => goTo(d.line, d.column)}
                >
                  {t(`graphql-source-${d.source}`)} {d.line}:{d.column}
                </button>{" "}
                {d.message}
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Show when={otherDiagnostics().length === 0 && diagnostics().length === 0 && sdl()}>
        <p class="uf-muted">{t("graphql-valid")}</p>
      </Show>
      <Show when={parts()}>
        {(response) => (
          <section class="uf-graphql-errors" aria-label={t("graphql-response-errors")}>
            <Show when={response().partial}>
              <p class="uf-warning">{t("graphql-partial")}</p>
            </Show>
            <Show when={response().errors.length > 0}>
              <h3>{t("graphql-response-errors")}</h3>
              <ul>
                <For each={response().errors}>
                  {(e) => (
                    <li>
                      <For each={e.locations}>
                        {([line, column]) => (
                          <button
                            type="button"
                            class="uf-link"
                            aria-label={t("graphql-goto", { line, column })}
                            onClick={() => goTo(line, column)}
                          >
                            {line}:{column}
                          </button>
                        )}
                      </For>{" "}
                      {e.message}
                      <Show when={e.path.length > 0}>
                        <code class="uf-muted"> {e.path.join(".")}</code>
                      </Show>
                    </li>
                  )}
                </For>
              </ul>
            </Show>
          </section>
        )}
      </Show>
    </div>
  );
}
