import { createEffect, createMemo, createSignal, For, onCleanup, Show } from "solid-js";
import type { CoreError, ExecEvent, ImplicitHeader } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Splitter } from "../shell/Splitter";
import { BodyTab } from "./BodyTab";
import { CodeEditor } from "./CodeEditor";
import { KeyValueTable } from "./KeyValueTable";
import { SettingsTab } from "./SettingsTab";
import { ResponsePane } from "./ResponsePane";
import { initialResponse, reduceResponse, type ResponseViewState } from "./response";
import {
  COMMON_HEADERS,
  COMMON_METHODS,
  isSoap,
  type AnyRequestDraft,
  type BodyDraft,
  type KeyValueDraft,
  type RequestDraft,
  type RequestSettingsDraft,
  type SoapDraft,
} from "./model";
import { paramsFromUrl, syncPathParams, urlWithParams } from "./url";

const HTTP_TABS = ["params", "path", "headers", "body", "auth", "settings", "docs"] as const;
const SOAP_TABS = ["headers", "body", "settings", "docs"] as const;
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
  const { i18n, transport, trees } = useApp();
  const { t } = i18n;
  const tree = trees.get(props.collectionId);
  const entry = createMemo(() => tree.entries().find((item) => item.id === props.requestId));
  const path = createMemo(() => entry()?.path ?? "");
  const [draft, setDraft] = createSignal<AnyRequestDraft>();
  const [loadError, setLoadError] = createSignal<CoreError>();
  const [tab, setTab] = createSignal<TabName>("params");
  const [response, setResponse] = createSignal<ResponseViewState>(initialResponse());
  const [execId, setExecId] = createSignal<number>();
  const [implicit, setImplicit] = createSignal<readonly ImplicitHeader[]>([]);
  const [saveState, setSaveState] = createSignal<SaveState>("idle");
  const [saveError, setSaveError] = createSignal<CoreError>();
  const methodListId = `uf-methods-${++editorSequence}`;

  const httpDraft = () => {
    const value = draft();
    return value && !isSoap(value) ? value : undefined;
  };
  const soapDraft = () => {
    const value = draft();
    return value && isSoap(value) ? value : undefined;
  };
  const tabs = (): readonly TabName[] => (soapDraft() ? SOAP_TABS : HTTP_TABS);
  const isSending = () => response().phase === "sending";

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
        setTab(isSoap(loaded) ? "body" : "params");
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
    editDraft((d) => (isSoap(d) ? d : fn(d)));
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
  const send = () => {
    const current = draft();
    const target = entry();
    if (!current || !target || isSending()) return;
    const generation = ++sendGeneration;
    cancelPending = false;
    setExecId(undefined);
    setResponse({ phase: "sending", stages: {} });
    transport
      .requestSend(props.collectionId, target.path, current, (event: ExecEvent) => {
        if (generation !== sendGeneration) return;
        setResponse((state) => reduceResponse(state, event));
      })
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
      });
  };
  const cancel = () => {
    if (!isSending()) return;
    cancelPending = true;
    const id = execId();
    if (id !== undefined) transport.requestCancel(id).catch(() => {});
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
      isSoap(d)
        ? { ...d, url }
        : {
            ...d,
            url,
            params: paramsFromUrl(url, d.params ?? []),
            pathParams: syncPathParams(url, d.pathParams ?? []),
          },
    );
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
              when={soapDraft()}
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
              <span class="uf-request-method uf-request-method-fixed">{SOAP_METHOD}</span>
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
                    {t(`request-tab-${name}`)}
                  </button>
                )}
              </For>
            </div>
            <div class="uf-request-tabpanel" role="tabpanel" aria-label={t(`request-tab-${tab()}`)}>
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
              <Show when={tab() === "body"}>
                <Show
                  when={soapDraft()}
                  fallback={
                    <Show when={httpDraft()}>
                      {(http) => (
                        <BodyTab
                          body={http().body ?? ({ type: "none" } as BodyDraft)}
                          onChange={(body) => editHttp((d) => ({ ...d, body }))}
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
              <Show when={tab() === "auth"}>
                <p class="uf-muted">{t("request-auth-placeholder")}</p>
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
            <ResponsePane state={response()} execId={execId()} />
          </div>
        </div>
      </Show>
    </div>
  );
}
