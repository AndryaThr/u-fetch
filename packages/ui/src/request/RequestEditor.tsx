import {
  createEffect,
  createMemo,
  createSignal,
  For,
  lazy,
  onCleanup,
  Show,
  Suspense,
} from "solid-js";
import type {
  CoreError,
  EffectiveAuth,
  EnvironmentsState,
  ExecEvent,
  ImplicitHeader,
  JsonValue,
  ResolvedVarView,
  ScriptReport,
  TemplatePreview,
} from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Dialog } from "../shell/Dialog";
import { Splitter } from "../shell/Splitter";
import { DiagnosticsDialog } from "../variables/DiagnosticsDialog";
import { SecretPromptDialog } from "../variables/SecretPromptDialog";
import { VariablesDialog } from "../variables/VariablesDialog";
import { AuthTab } from "./AuthTab";
import { CodegenDialog } from "./CodegenDialog";
import { BodyTab } from "./BodyTab";
import { CodeEditor } from "./CodeEditor";
import { KeyValueTable } from "./KeyValueTable";
import { SettingsTab } from "./SettingsTab";
import { ResponsePane } from "./ResponsePane";
import { ScriptsTab } from "./ScriptsTab";
import type { AssertionChoice } from "./JsonTree";
import { initialResponse, reduceResponse, type ResponseViewState } from "./response";
import {
  COMMON_HEADERS,
  COMMON_METHODS,
  isGraphql,
  isRequest,
  isSoap,
  type AnyRequestDraft,
  type GraphqlDraft,
  type BodyDraft,
  type KeyValueDraft,
  type RequestDraft,
  type RequestSettingsDraft,
  type SoapDraft,
} from "./model";
import { paramsFromUrl, syncPathParams, urlWithParams } from "./url";

const HTTP_TABS = [
  "params",
  "path",
  "headers",
  "body",
  "auth",
  "scripts",
  "settings",
  "docs",
] as const;
const SOAP_TABS = ["headers", "body", "settings", "docs"] as const;
const GRAPHQL_TABS = ["body", "headers", "auth", "scripts", "settings", "docs"] as const;
/** Code GraphQL (CodeMirror + cm6-graphql) chargé à la première requête GraphQL. */
const GraphqlPanel = lazy(() => import("../graphql/GraphqlPanel"));
type TabName = (typeof HTTP_TABS)[number];
const SOAP_METHOD = "POST";
const SOAP_VERSIONS = ["1.1", "1.2"] as const;
let editorSequence = 0;

type SaveState = "idle" | "pending" | "saving" | "saved" | "error";

/**
 * Éditeur d'une requête HTTP ou SOAP : brouillon local, enregistrement
 * automatique, envoi par le moteur et réponse en volet scindé.
 */
export function RequestEditor(props: {
  collectionId: string;
  requestId: string;
  splitOrientation: "vertical" | "horizontal";
  splitSize: number;
  onSplitResize(size: number): void;
}) {
  const { i18n, transport, trees, settings } = useApp();
  const { t } = i18n;
  const tree = trees.get(props.collectionId);
  const entry = createMemo(() => tree.entries().find((item) => item.id === props.requestId));
  const path = createMemo(() => entry()?.path ?? "");
  const [draft, setDraft] = createSignal<AnyRequestDraft>();
  const [loadError, setLoadError] = createSignal<CoreError>();
  const [tab, setTab] = createSignal<TabName>("params");
  const [response, setResponse] = createSignal<ResponseViewState>(initialResponse());
  const [scriptReports, setScriptReports] = createSignal<readonly ScriptReport[]>([]);
  const [execId, setExecId] = createSignal<number>();
  const [implicit, setImplicit] = createSignal<readonly ImplicitHeader[]>([]);
  const [saveState, setSaveState] = createSignal<SaveState>("idle");
  const [saveError, setSaveError] = createSignal<CoreError>();
  const [envState, setEnvState] = createSignal<EnvironmentsState>();
  const [varsVersion, setVarsVersion] = createSignal(0);
  const [urlPreview, setUrlPreview] = createSignal<TemplatePreview>();
  const [authInfo, setAuthInfo] = createSignal<EffectiveAuth>();
  const [varsOpen, setVarsOpen] = createSignal(false);
  const [diagOpen, setDiagOpen] = createSignal(false);
  const [codegenOpen, setCodegenOpen] = createSignal(false);
  const [envError, setEnvError] = createSignal<CoreError>();
  const [confirmSend, setConfirmSend] = createSignal(false);
  const [secretPrompt, setSecretPrompt] = createSignal<string>();
  const methodListId = `uf-methods-${++editorSequence}`;

  const httpDraft = () => {
    const value = draft();
    return value && !isSoap(value) && !isGraphql(value) ? value : undefined;
  };
  const gqlDraft = () => {
    const value = draft();
    return value && isGraphql(value) ? value : undefined;
  };
  /** Brouillon qui porte une auth (HTTP ou GraphQL). */
  const authDraft = () => httpDraft() ?? gqlDraft();
  const soapDraft = () => {
    const value = draft();
    return value && isSoap(value) ? value : undefined;
  };
  const tabs = (): readonly TabName[] =>
    soapDraft() ? SOAP_TABS : gqlDraft() ? GRAPHQL_TABS : HTTP_TABS;
  const tabLabel = (name: TabName) =>
    name === "body" && gqlDraft() ? t("graphql-tab-query") : t(`request-tab-${name}`);
  const isSending = () => response().phase === "sending";
  const activeEnv = () => envState()?.environments.find((env) => env.active);

  // Environnements de la collection (sélecteur et gestionnaire).
  createEffect(() => {
    const id = props.collectionId;
    transport
      .environmentsList(id)
      .then((state) => setEnvState(state))
      .catch(() => {});
  });

  // Aperçu des variables de l'URL : jetons cliquables et URL résolue.
  let urlPreviewSeq = 0;
  let urlPreviewTimer: ReturnType<typeof setTimeout> | undefined;
  createEffect(() => {
    const value = draft()?.url ?? "";
    const target = path();
    varsVersion();
    const seq = ++urlPreviewSeq;
    if (urlPreviewTimer !== undefined) clearTimeout(urlPreviewTimer);
    if (!target || !draft()) {
      setUrlPreview(undefined);
      return;
    }
    urlPreviewTimer = setTimeout(() => {
      transport
        .resolvePreview(props.collectionId, target, value)
        .then((preview) => {
          if (seq === urlPreviewSeq) setUrlPreview(preview);
        })
        .catch(() => {
          if (seq === urlPreviewSeq) setUrlPreview(undefined);
        });
    }, 200);
  });
  onCleanup(() => {
    if (urlPreviewTimer !== undefined) clearTimeout(urlPreviewTimer);
    urlPreviewSeq += 1;
  });

  // Auth effective (héritage résolu) pour l'onglet Auth.
  let authSeq = 0;
  let authTimer: ReturnType<typeof setTimeout> | undefined;
  createEffect(() => {
    const current = draft();
    const target = path();
    const active = tab();
    if (!current || !target || active !== "auth" || isSoap(current)) return;
    const seq = ++authSeq;
    if (authTimer !== undefined) clearTimeout(authTimer);
    authTimer = setTimeout(() => {
      transport
        .requestAuth(props.collectionId, target, current)
        .then((info) => {
          if (seq === authSeq) setAuthInfo(info);
        })
        .catch(() => {
          if (seq === authSeq) setAuthInfo(undefined);
        });
    }, 150);
  });
  onCleanup(() => {
    if (authTimer !== undefined) clearTimeout(authTimer);
    authSeq += 1;
  });

  // Chargement initial du brouillon depuis le fichier.
  createEffect(() => {
    const current = entry();
    if (!current || draft()) return;
    transport
      .requestRead(props.collectionId, current.path)
      .then((value) => {
        if (draft()) return;
        const loaded = value as AnyRequestDraft;
        setDraft(loaded);
        setSaveState("saved");
        setTab(isSoap(loaded) || isGraphql(loaded) ? "body" : "params");
      })
      .catch((error: CoreError) => setLoadError(error));
  });

  // Enregistrement automatique, sérialisé : une seule écriture à la fois.
  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  let unsaved: AnyRequestDraft | undefined;
  let saving = false;
  let saveSeq = 0;

  const flushSave = () => {
    if (saveTimer !== undefined) {
      clearTimeout(saveTimer);
      saveTimer = undefined;
    }
    const value = unsaved;
    const target = path();
    if (!value || !target) return;
    if (saving) {
      // Une écriture est en cours : on réessaie dès qu'elle est finie.
      saveTimer = setTimeout(flushSave, 100);
      return;
    }
    unsaved = undefined;
    saving = true;
    const seq = ++saveSeq;
    setSaveState("saving");
    transport
      .requestSave(props.collectionId, target, value)
      .then(() => {
        if (seq !== saveSeq) return;
        saving = false;
        if (unsaved) {
          setSaveState("pending");
          saveTimer = setTimeout(flushSave, 200);
        } else {
          setSaveState("saved");
        }
      })
      .catch((error: CoreError) => {
        if (seq !== saveSeq) return;
        saving = false;
        setSaveState("error");
        setSaveError(error);
      });
  };
  const scheduleSave = (value: AnyRequestDraft) => {
    unsaved = value;
    setSaveState("pending");
    if (saveTimer !== undefined) clearTimeout(saveTimer);
    saveTimer = setTimeout(flushSave, 500);
  };
  const replaceDraft = (next: AnyRequestDraft) => {
    setDraft(next);
    setSaveError(undefined);
    scheduleSave(next);
  };
  const editDraft = (fn: (d: AnyRequestDraft) => AnyRequestDraft) => {
    const current = draft();
    if (!current) return;
    replaceDraft(fn(current));
  };
  const editHttp = (fn: (d: RequestDraft) => RequestDraft) =>
    editDraft((d) => (isSoap(d) || isGraphql(d) ? d : fn(d)));
  const editAuth = (auth: RequestDraft["auth"]) =>
    editDraft((d) => (isSoap(d) ? d : { ...d, auth }));
  const editSoap = (fn: (d: SoapDraft) => SoapDraft) => editDraft((d) => (isSoap(d) ? fn(d) : d));

  onCleanup(() => {
    // Dernière frappe avant de changer d'onglet : on lance l'écriture sans attendre.
    flushSave();
  });

  // En-têtes implicites recalculés par le cœur (grisés dans l'onglet Headers).
  let implicitTimer: ReturnType<typeof setTimeout> | undefined;
  let implicitSeq = 0;
  createEffect(() => {
    const current = draft();
    const target = path();
    if (!current || !target) return;
    const seq = ++implicitSeq;
    if (implicitTimer !== undefined) clearTimeout(implicitTimer);
    implicitTimer = setTimeout(() => {
      transport
        .requestImplicitHeaders(props.collectionId, target, current)
        .then((list) => {
          if (seq === implicitSeq) setImplicit(list);
        })
        .catch(() => {});
    }, 200);
  });
  onCleanup(() => {
    if (implicitTimer !== undefined) clearTimeout(implicitTimer);
    implicitSeq += 1;
  });

  // Envoi / annulation.
  let sendGeneration = 0;
  let cancelPending = false;
  const sendNow = () => {
    const current = draft();
    const target = entry();
    if (!current || !target || isSending()) return;
    const generation = ++sendGeneration;
    cancelPending = false;
    setExecId(undefined);
    setScriptReports([]);
    setResponse({ phase: "sending", stages: {} });
    transport
      .requestSend(
        props.collectionId,
        target.path,
        current,
        (event: ExecEvent) => {
          if (generation !== sendGeneration) return;
          setResponse((state) => reduceResponse(state, event));
        },
        (report) => {
          if (generation !== sendGeneration) return;
          setScriptReports((reports) => [...reports, report]);
        },
      )
      .then((id) => {
        if (generation !== sendGeneration) return;
        setExecId(id);
        if (cancelPending) {
          cancelPending = false;
          transport.requestCancel(id).catch(() => {});
        }
      })
      .catch((error: CoreError) => {
        if (generation !== sendGeneration) return;
        setResponse({ phase: "failed", stages: {}, error });
        if (error.code === "secret-missing") {
          const name = error.args.name;
          if (typeof name === "string" && name !== "") setSecretPrompt(name);
        }
      });
  };
  const send = () => {
    if (!draft() || !entry() || isSending()) return;
    const protectedEnv = activeEnv()?.protected === true;
    const ask = settings.get<boolean>("general.confirmations.sendProtected") !== false;
    if (protectedEnv && ask) {
      setConfirmSend(true);
      return;
    }
    sendNow();
  };
  const confirmProtectedSend = () => {
    setConfirmSend(false);
    sendNow();
  };
  const cancel = () => {
    if (!isSending()) return;
    cancelPending = true;
    const id = execId();
    if (id !== undefined) transport.requestCancel(id).catch(() => {});
  };
  const addAssertion = (kind: AssertionChoice, expression: string, value: JsonValue) => {
    transport
      .assertionGenerate(expression, kind, value)
      .then((code) => {
        editDraft((current) => {
          if (isSoap(current)) return current;
          const scripts = { ...current.scripts };
          const existing = scripts.postResponse ?? "";
          scripts.postResponse = existing.trim() === "" ? code : `${existing.trimEnd()}\n${code}`;
          return { ...current, scripts };
        });
      })
      .catch(() => {});
  };
  const saveSnapshot = (name: string, ignore: string[]) => {
    const id = execId();
    const meta = response().meta;
    if (id === undefined || !meta) {
      return Promise.reject({ code: "response-expired", args: {} } satisfies CoreError);
    }
    return transport.snapshotSave(
      props.collectionId,
      path(),
      name,
      id,
      meta as unknown as JsonValue,
      ignore,
    );
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Enter" && e.ctrlKey) {
      e.preventDefault();
      e.stopPropagation();
      send();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
      e.preventDefault();
      e.stopPropagation();
      flushSave();
    }
  };

  const setUrl = (url: string) =>
    editDraft((d) =>
      isSoap(d) || isGraphql(d)
        ? { ...d, url }
        : {
            ...d,
            url,
            params: paramsFromUrl(url, d.params ?? []),
            pathParams: syncPathParams(url, d.pathParams ?? []),
          },
    );
  // Commande cURL collée dans la barre d'URL : la requête est remplie (plan 22).
  const [curlError, setCurlError] = createSignal<CoreError>();
  const pasteUrl = (e: ClipboardEvent) => {
    const text = e.clipboardData?.getData("text/plain") ?? "";
    const current = draft();
    if (!current || !isRequest(current) || !/^\s*curl(\.exe)?\s/.test(text)) return;
    e.preventDefault();
    setCurlError(undefined);
    transport
      .curlToRequest(text)
      .then((parsed) => {
        const p = parsed as RequestDraft;
        editHttp((d) => ({
          ...d,
          method: p.method,
          url: p.url,
          params: paramsFromUrl(p.url, []),
          pathParams: syncPathParams(p.url, []),
          headers: p.headers ?? [],
          body: p.body,
        }));
      })
      .catch((error) => setCurlError(error as CoreError));
  };
  const setParams = (params: KeyValueDraft[]) =>
    editHttp((d) => ({ ...d, params, url: urlWithParams(d.url, params) }));
  const setSettings = (settings: RequestSettingsDraft) =>
    editDraft((d) => {
      const next: AnyRequestDraft = { ...d };
      if (Object.keys(settings).length === 0) delete next.settings;
      else next.settings = settings;
      return next;
    });
  const saveText = () => {
    switch (saveState()) {
      case "pending":
      case "saving":
        return t("request-saving");
      case "saved":
        return t("request-saved");
      case "error":
        return t("request-save-error");
      default:
        return "";
    }
  };
  const methodColor = (method: string) =>
    `var(--uf-color-method-${method.trim().toLowerCase()}, var(--uf-color-fg))`;
  const variableTooltip = (reference: ResolvedVarView): string => {
    if (reference.value === null || reference.value === undefined) {
      return t("variables-undefined", { name: reference.name });
    }
    const scope = reference.scope ? t(`variables-scope-${reference.scope}`) : "";
    return t("variables-hover", {
      name: reference.name,
      scope,
      scopeName: reference.scopeName ?? "",
      value: reference.value,
    });
  };
  const previewTemplate = (template: string) =>
    transport.resolvePreview(props.collectionId, path(), template);
  const changeEnvironment = (id: string | null) => {
    setEnvError(undefined);
    transport
      .environmentActivate(props.collectionId, id)
      .then((state) => {
        setEnvState(state);
        setVarsVersion((version) => version + 1);
      })
      .catch((reason: CoreError) => setEnvError(reason));
  };
  const variablesChanged = (state: EnvironmentsState) => {
    setEnvState(state);
    setVarsVersion((version) => version + 1);
  };

  return (
    <div class="uf-request" data-zone="ui" onKeyDown={onKeyDown}>
      <Show
        when={draft() && entry()}
        fallback={
          <div class="uf-view uf-empty">
            <Show
              when={loadError()}
              fallback={
                <p class="uf-muted">{t(tree.loaded() ? "request-missing" : "request-loading")}</p>
              }
            >
              {(error) => (
                <p class="uf-error" role="alert">
                  {i18n.error(error())}
                </p>
              )}
            </Show>
          </div>
        }
      >
        <header class="uf-request-head">
          <div class="uf-request-line">
            <Show
              when={soapDraft() || gqlDraft()}
              fallback={
                <input
                  class="uf-request-method"
                  style={{ color: methodColor(httpDraft()?.method ?? "") }}
                  list={methodListId}
                  aria-label={t("request-method")}
                  spellcheck={false}
                  autocomplete="off"
                  value={httpDraft()?.method ?? ""}
                  onInput={(e) => editHttp((d) => ({ ...d, method: e.currentTarget.value }))}
                />
              }
            >
              <span class="uf-request-method uf-request-method-fixed">
                {gqlDraft() ? (gqlDraft()!.transport === "get" ? "GET" : "POST") : SOAP_METHOD}
              </span>
            </Show>
            <datalist id={methodListId}>
              <For each={COMMON_METHODS}>{(method) => <option value={method} />}</For>
            </datalist>
            <input
              class="uf-request-url"
              type="text"
              aria-label={t("request-url")}
              placeholder={t("request-url-placeholder")}
              spellcheck={false}
              autocomplete="off"
              value={draft()?.url ?? ""}
              onInput={(e) => setUrl(e.currentTarget.value)}
              onPaste={pasteUrl}
            />
            <button
              type="button"
              class="uf-primary uf-request-send"
              disabled={isSending()}
              title={t("request-send-shortcut")}
              onClick={send}
            >
              <Icon name="action.send" /> {t("request-send")}
            </button>
            <Show when={isSending()}>
              <button type="button" class="uf-request-cancel" onClick={cancel}>
                {t("request-cancel")}
              </button>
            </Show>
          </div>
          <div class="uf-request-env">
            <label class="uf-request-field">
              <span>{t("variables-environment")}</span>
              <select
                aria-label={t("variables-environment")}
                value={envState()?.active ?? ""}
                onChange={(e) => changeEnvironment(e.currentTarget.value || null)}
              >
                <option value="">{t("variables-no-environment")}</option>
                <For each={envState()?.environments ?? []}>
                  {(env) => <option value={env.id}>{env.name}</option>}
                </For>
              </select>
            </label>
            <Show when={activeEnv()?.protected}>
              <Icon name="env.protected" label={t("variables-protected")} />
            </Show>
            <button type="button" class="uf-link" onClick={() => setVarsOpen(true)}>
              {t("variables-manage")}
            </button>
            <button type="button" class="uf-link" onClick={() => setDiagOpen(true)}>
              {t("diagnostics-title")}
            </button>
            <button type="button" class="uf-link" onClick={() => setCodegenOpen(true)}>
              {t("codegen-title")}
            </button>
            <Show when={envError()}>
              {(reason) => (
                <span class="uf-error" role="alert">
                  {i18n.error(reason())}
                </span>
              )}
            </Show>
          </div>
          <Show when={urlPreview() && urlPreview()!.refs.length > 0}>
            <p class="uf-var-preview" aria-label={t("variables-preview")}>
              <For each={urlPreview()!.refs}>
                {(reference) => (
                  <span
                    class="uf-var-chip"
                    classList={{ "uf-var-undefined": reference.value == null }}
                    title={variableTooltip(reference)}
                  >
                    {reference.name}
                  </span>
                )}
              </For>
              <span class="uf-muted uf-var-preview-text">{urlPreview()!.text}</span>
            </p>
          </Show>
          <p class="uf-request-save" role="status">
            {saveText()}
          </p>
          <Show when={saveError()}>
            {(error) => (
              <p class="uf-error" role="alert">
                {i18n.error(error())}
              </p>
            )}
          </Show>
          <Show when={curlError()}>
            {(error) => (
              <p class="uf-error" role="alert">
                {i18n.error(error())}
              </p>
            )}
          </Show>
        </header>
        <div
          class="uf-request-split"
          classList={{ "uf-request-split-columns": props.splitOrientation === "horizontal" }}
        >
          <div class="uf-request-pane">
            <div class="uf-request-tabs" role="tablist" aria-label={t("request-tabs")}>
              <For each={tabs()}>
                {(name) => (
                  <button
                    type="button"
                    role="tab"
                    aria-selected={tab() === name}
                    onClick={() => setTab(name)}
                  >
                    {tabLabel(name)}
                  </button>
                )}
              </For>
            </div>
            <div class="uf-request-tabpanel" role="tabpanel" aria-label={tabLabel(tab())}>
              <Show when={tab() === "params" && httpDraft()}>
                {(http) => (
                  <KeyValueTable
                    rows={http().params ?? []}
                    onChange={setParams}
                    bulk
                    label={t("request-tab-params")}
                  />
                )}
              </Show>
              <Show when={tab() === "path" && httpDraft()}>
                <div class="uf-request-path">
                  <p class="uf-muted">{t("request-path-hint")}</p>
                  <Show when={(httpDraft()?.pathParams ?? []).length === 0}>
                    <p class="uf-muted">{t("request-path-empty")}</p>
                  </Show>
                  <Show when={(httpDraft()?.pathParams ?? []).length > 0}>
                    <KeyValueTable
                      rows={httpDraft()?.pathParams ?? []}
                      onChange={(rows) => editHttp((d) => ({ ...d, pathParams: rows }))}
                      label={t("request-tab-path")}
                    />
                  </Show>
                </div>
              </Show>
              <Show when={tab() === "headers"}>
                <div class="uf-request-headers">
                  <KeyValueTable
                    rows={draft()?.headers ?? []}
                    onChange={(rows) => editDraft((d) => ({ ...d, headers: rows }))}
                    suggestions={COMMON_HEADERS}
                    bulk
                    label={t("request-tab-headers")}
                  />
                  <Show when={implicit().length > 0}>
                    <section class="uf-implicit-headers" aria-label={t("request-headers-implicit")}>
                      <h3>{t("request-headers-implicit")}</h3>
                      <p class="uf-muted">{t("request-headers-implicit-hint")}</p>
                      <table class="uf-kv uf-implicit-table">
                        <tbody>
                          <For each={implicit()}>
                            {(header) => (
                              <tr class="uf-implicit-row">
                                <td>
                                  <input
                                    type="checkbox"
                                    disabled
                                    aria-label={t("request-header-implicit", { name: header.name })}
                                  />
                                </td>
                                <td>{header.name}</td>
                                <td>{header.value ?? t("request-header-computed")}</td>
                                <td />
                              </tr>
                            )}
                          </For>
                        </tbody>
                      </table>
                    </section>
                  </Show>
                </div>
              </Show>
              <Show when={tab() === "body" && gqlDraft()}>
                {(gql) => (
                  <Suspense fallback={<p class="uf-muted">{t("request-loading")}</p>}>
                    <GraphqlPanel
                      collectionId={props.collectionId}
                      path={path()}
                      draft={gql()}
                      execId={execId()}
                      done={response().phase === "done"}
                      onChange={(next: GraphqlDraft) => replaceDraft(next)}
                    />
                  </Suspense>
                )}
              </Show>
              <Show when={tab() === "body" && !gqlDraft()}>
                <Show
                  when={soapDraft()}
                  fallback={
                    <Show when={httpDraft()}>
                      {(http) => (
                        <BodyTab
                          body={http().body ?? ({ type: "none" } as BodyDraft)}
                          onChange={(body) => editHttp((d) => ({ ...d, body }))}
                          preview={previewTemplate}
                          variableLabel={variableTooltip}
                          previewKey={varsVersion()}
                        />
                      )}
                    </Show>
                  }
                >
                  {(soap) => (
                    <div class="uf-soap-body">
                      <div class="uf-soap-fields">
                        <label class="uf-request-field">
                          <span>{t("request-soap-version")}</span>
                          <select
                            value={soap().soapVersion}
                            onChange={(e) =>
                              editSoap((d) => ({
                                ...d,
                                soapVersion: e.currentTarget.value as SoapDraft["soapVersion"],
                              }))
                            }
                          >
                            <For each={SOAP_VERSIONS}>
                              {(version) => <option value={version}>{version}</option>}
                            </For>
                          </select>
                        </label>
                        <label class="uf-request-field">
                          <span>{t("request-soap-action")}</span>
                          <input
                            type="text"
                            value={soap().action ?? ""}
                            spellcheck={false}
                            onInput={(e) =>
                              editSoap((d) => ({ ...d, action: e.currentTarget.value }))
                            }
                          />
                        </label>
                      </div>
                      <div class="uf-body-editor">
                        <CodeEditor
                          value={soap().envelope}
                          language="xml"
                          label={t("request-soap-envelope")}
                          onChange={(envelope) => editSoap((d) => ({ ...d, envelope }))}
                        />
                      </div>
                    </div>
                  )}
                </Show>
              </Show>
              <Show when={tab() === "auth" && authDraft()}>
                {(owner) => (
                  <AuthTab
                    auth={owner().auth}
                    effective={authInfo()}
                    path={path()}
                    onChange={editAuth}
                  />
                )}
              </Show>
              <Show when={tab() === "scripts" && authDraft()}>
                {(owner) => (
                  <ScriptsTab
                    collectionId={props.collectionId}
                    scripts={owner().scripts}
                    onChange={(scripts) => editDraft((current) => ({ ...current, scripts }))}
                  />
                )}
              </Show>
              <Show when={tab() === "settings"}>
                <SettingsTab settings={draft()?.settings ?? {}} onChange={setSettings} />
              </Show>
              <Show when={tab() === "docs"}>
                <div class="uf-request-docs">
                  <p class="uf-muted">{t("request-docs-hint")}</p>
                  <div class="uf-body-editor">
                    <CodeEditor
                      value={draft()?.docs ?? ""}
                      label={t("request-docs")}
                      onChange={(docs) => editDraft((d) => ({ ...d, docs }))}
                    />
                  </div>
                </div>
              </Show>
            </div>
          </div>
          <Splitter
            orientation={props.splitOrientation}
            size={props.splitSize}
            min={160}
            max={1400}
            label={t("request-split-label")}
            onResize={props.onSplitResize}
          />
          <div
            class="uf-response-pane"
            style={
              props.splitOrientation === "horizontal"
                ? { height: `${props.splitSize}px` }
                : { width: `${props.splitSize}px` }
            }
          >
            <ResponsePane
              state={response()}
              execId={execId()}
              reports={scriptReports()}
              onAssertion={addAssertion}
              onSnapshot={saveSnapshot}
            />
          </div>
        </div>
      </Show>
      <Show when={varsOpen()}>
        <VariablesDialog
          collectionId={props.collectionId}
          onClose={() => setVarsOpen(false)}
          onState={variablesChanged}
        />
      </Show>
      <Show when={diagOpen()}>
        <DiagnosticsDialog collectionId={props.collectionId} onClose={() => setDiagOpen(false)} />
      </Show>
      <Show when={codegenOpen() && draft()}>
        <CodegenDialog
          collectionId={props.collectionId}
          path={path()}
          request={draft()!}
          onClose={() => setCodegenOpen(false)}
        />
      </Show>
      <Show when={confirmSend()}>
        <Dialog
          title={t("variables-protected-confirm-title")}
          onClose={() => setConfirmSend(false)}
        >
          <p>{t("variables-protected-confirm-body", { name: activeEnv()?.name ?? "" })}</p>
          <div class="uf-dialog-actions">
            <button type="button" onClick={() => setConfirmSend(false)}>
              {t("request-cancel")}
            </button>
            <button type="button" class="uf-primary" onClick={confirmProtectedSend}>
              {t("request-send")}
            </button>
          </div>
        </Dialog>
      </Show>
      <Show when={secretPrompt()}>
        {(name) => (
          <SecretPromptDialog
            collectionId={props.collectionId}
            envId={activeEnv()?.id ?? "collection"}
            name={name()}
            onClose={() => setSecretPrompt(undefined)}
            onSaved={() => {
              setSecretPrompt(undefined);
              sendNow();
            }}
          />
        )}
      </Show>
    </div>
  );
}
