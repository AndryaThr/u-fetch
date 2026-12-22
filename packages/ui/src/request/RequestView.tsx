import { useEffect, useId, useState, type ClipboardEvent, type KeyboardEvent } from "react";
import type { CoreError, ImplicitHeader, JsonValue } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { Pane } from "../ui/pane";
import { cn } from "../ui/cn";
import { Dialog, DialogActions } from "../ui/dialog";
import { Empty } from "../ui/empty";
import { Select } from "../ui/field";
import { methodColor } from "../ui/method";
import { Panel, PanelGroup, PanelHandle } from "../ui/resizable";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import type { RequestSplit } from "../uiState";
import { DiagnosticsDialog } from "../variables/DiagnosticsDialog";
import { SecretPromptDialog } from "../variables/SecretPromptDialog";
import { VariablesDialog } from "../variables/VariablesDialog";
import { AuthTab } from "./AuthTab";
import { BodyTab } from "./BodyTab";
import { CodeEditor } from "./CodeEditor";
import { CodegenDialog } from "./CodegenDialog";
import { KeyValueTable } from "./KeyValueTable";
import {
  COMMON_HEADERS,
  COMMON_METHODS,
  isGraphql,
  isRequest,
  isSoap,
  type AnyRequestDraft,
  type RequestDraft,
} from "./model";
import { ResponsePane } from "./ResponsePane";
import { ScriptsTab } from "./ScriptsTab";
import { SettingsTab } from "./SettingsTab";
import { UrlVariables } from "./UrlVariables";
import { paramsFromUrl, syncPathParams, urlWithParams } from "./url";
import { useDraft } from "./useRequest";

type TabName = "params" | "auth" | "headers" | "body" | "scripts" | "settings" | "docs";
type OpenDialog = "variables" | "diagnostics" | "codegen";
const ignore = () => {};

const tabsOf = (draft: AnyRequestDraft): readonly TabName[] => {
  if (isSoap(draft)) return ["body", "headers", "settings", "docs"];
  if (isGraphql(draft)) return ["body", "auth", "headers", "scripts", "settings", "docs"];
  return ["params", "auth", "headers", "body", "scripts", "settings", "docs"];
};

/** Lignes actives et nommées, pour le compteur des onglets. */
const count = (rows: { name: string; enabled?: boolean }[] | undefined) =>
  rows?.filter((row) => row.enabled !== false && row.name !== "").length ?? 0;

/** Requête, puis réponse, avec une poignée entre les deux. */
export function RequestView({
  collectionId,
  requestId,
  split,
  onSplitToggle,
  onSplitResize,
}: {
  collectionId: string;
  requestId: string;
  split: RequestSplit;
  onSplitToggle(): void;
  onSplitResize(size: number): void;
}) {
  const { i18n, transport, settings, runs, environments: allEnvironments } = useApp();
  const { t } = i18n;
  const { path, draft, edit, save, saveState, saveError, loadError, missing } = useDraft(
    collectionId,
    requestId,
  );
  const run = runs.get(collectionId, requestId);
  const { response, execId, reports, missingSecret } = useSignal(run.state);
  useSignal(settings.effective);
  const methodsId = useId();
  const store = allEnvironments.get(collectionId);
  const environments = useSignal(store.state);
  const [dialog, setDialog] = useState<OpenDialog>();
  const [confirming, setConfirming] = useState(false);
  const [error, setError] = useState<CoreError>();

  useEffect(() => void store.load().catch(ignore), [store]);

  if (!draft || !path) {
    const failed = loadError !== undefined || missing;
    return (
      <Pane className="flex-1">
        {failed ? (
          <Empty
            illustration="load-error"
            text={loadError ? i18n.error(loadError) : t("request-missing")}
          />
        ) : (
          <p role="status" className="p-4 text-fg-muted">
            {t("request-loading")}
          </p>
        )}
      </Pane>
    );
  }

  const http = isSoap(draft) || isGraphql(draft) ? undefined : draft;
  const environment = environments?.environments.find((env) => env.active);
  const sending = response.phase === "sending";
  const sendNow = () => {
    setConfirming(false);
    run.send(path, draft);
  };
  const trySend = () => {
    if (sending) return;
    const ask = settings.get<boolean>("general.confirmations.sendProtected") !== false;
    if (environment?.protected && ask) setConfirming(true);
    else sendNow();
  };
  const editHttp = (change: (d: RequestDraft) => RequestDraft) =>
    edit((d) => (isSoap(d) || isGraphql(d) ? d : change(d)));
  const setUrl = (url: string) =>
    edit((d) =>
      isSoap(d) || isGraphql(d)
        ? { ...d, url }
        : {
            ...d,
            url,
            params: paramsFromUrl(url, d.params),
            pathParams: syncPathParams(url, d.pathParams),
          },
    );
  // Commande cURL collée dans la barre d'URL : la requête est remplie (plan 22).
  const onPaste = (e: ClipboardEvent) => {
    const text = e.clipboardData.getData("text/plain");
    if (!isRequest(draft) || !/^\s*curl(\.exe)?\s/.test(text)) return;
    e.preventDefault();
    setError(undefined);
    transport
      .curlToRequest(text)
      .then((value) => {
        const { method, url, headers, body } = value as RequestDraft;
        editHttp((d) => ({
          ...d,
          method,
          url,
          params: paramsFromUrl(url),
          pathParams: syncPathParams(url),
          headers: headers ?? [],
          body,
        }));
      })
      .catch((reason: CoreError) => setError(reason));
  };
  const onKeyDown = (e: KeyboardEvent) => {
    // React fait aussi remonter les touches des dialogues ouverts d'ici.
    if (!e.ctrlKey || !e.currentTarget.contains(e.target as Node)) return;
    if (e.key === "Enter") trySend();
    else if (e.key.toLowerCase() === "s") void save();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  const stacked = split.orientation === "horizontal";
  const shownError = error ?? saveError;
  // SOAP et GraphQL : la méthode découle du transport, elle ne s'édite pas.
  const fixedMethod = isGraphql(draft) && draft.transport === "get" ? "GET" : "POST";

  return (
    <div className="flex min-h-0 flex-1 flex-col" onKeyDownCapture={onKeyDown}>
      <Pane className="shrink-0 gap-2 border-b border-border p-3">
        <div className="flex items-center gap-2">
          <h1 className="min-w-0 truncate font-semibold">{draft.name}</h1>
          <span
            role="status"
            className={cn("flex-1 text-fg-muted", saveState === "error" && "text-danger")}
          >
            {saveState === "saved" && t("request-saved")}
            {saveState === "error" && t("request-save-error")}
            {(saveState === "pending" || saveState === "saving") && t("request-saving")}
          </span>
          {environment?.protected && (
            <Icon name="env.protected" label={t("variables-protected")} className="text-warning" />
          )}
          <Select
            className="max-w-52"
            aria-label={t("variables-environment")}
            value={environments?.active ?? ""}
            onChange={(e) => {
              setError(undefined);
              transport
                .environmentActivate(collectionId, e.target.value || null)
                .then(store.set)
                .catch((reason: CoreError) => setError(reason));
            }}
          >
            <option value="">{t("variables-no-environment")}</option>
            {environments?.environments.map((env) => (
              <option key={env.id} value={env.id}>
                {env.name}
              </option>
            ))}
          </Select>
          {(
            [
              ["variables", "env.manage", "variables-manage"],
              ["codegen", "action.code", "codegen-title"],
              ["diagnostics", "action.check", "diagnostics-title"],
            ] as const
          ).map(([name, icon, label]) => (
            <Button
              key={name}
              variant="ghost"
              size="icon"
              aria-label={t(label)}
              title={t(label)}
              onClick={() => setDialog(name)}
            >
              <Icon name={icon} />
            </Button>
          ))}
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("action-split-toggle")}
            title={t("action-split-toggle")}
            onClick={onSplitToggle}
          >
            <Icon name={stacked ? "layout.columns" : "layout.stacked"} />
          </Button>
        </div>
        <div className="flex items-center gap-2">
          <div className="flex h-9 min-w-0 flex-1 items-center rounded-md border border-border focus-within:border-focus">
            {http ? (
              <input
                className={cn(
                  "h-full w-24 rounded-l-md bg-transparent px-3 font-bold outline-none focus-visible:bg-bg-hover",
                  methodColor(http.method),
                )}
                list={methodsId}
                aria-label={t("request-method")}
                spellCheck={false}
                autoComplete="off"
                value={http.method}
                onChange={(e) => editHttp((d) => ({ ...d, method: e.target.value }))}
              />
            ) : (
              <span className={cn("w-24 px-3 font-bold", methodColor(fixedMethod))}>
                {fixedMethod}
              </span>
            )}
            <datalist id={methodsId}>
              {COMMON_METHODS.map((method) => (
                <option key={method} value={method} />
              ))}
            </datalist>
            <span className="h-5 w-px bg-border" />
            <input
              className="h-full min-w-0 flex-1 rounded-r-md bg-transparent px-3 font-editor outline-none placeholder:text-fg-muted"
              aria-label={t("request-url")}
              placeholder={t("request-url-placeholder")}
              spellCheck={false}
              autoComplete="off"
              value={draft.url}
              onChange={(e) => setUrl(e.target.value)}
              onPaste={onPaste}
            />
          </div>
          {sending ? (
            <Button className="h-9 min-w-28" onClick={run.cancel}>
              {t("request-cancel")}
            </Button>
          ) : (
            <Button
              variant="primary"
              className="h-9 min-w-28"
              title={t("request-send-shortcut")}
              onClick={trySend}
            >
              <Icon name="action.send" />
              {t("request-send")}
            </Button>
          )}
        </div>
        <UrlVariables collectionId={collectionId} path={path} url={draft.url} />
        <UnverifiedTls collectionId={collectionId} path={path} draft={draft} />
        {shownError && (
          <p role="alert" className="text-danger">
            {i18n.error(shownError)}
          </p>
        )}
      </Pane>

      <PanelGroup
        key={split.orientation}
        orientation={stacked ? "vertical" : "horizontal"}
        className="min-h-0 flex-1"
      >
        <Panel id="request" minSize={140} className="flex">
          <Pane className="flex-1">
            <Tabs defaultValue={tabsOf(draft)[0]}>
              <TabsList aria-label={t("request-tabs")} className="border-b border-border px-1">
                {tabsOf(draft).map((name) => (
                  <TabsTrigger key={name} value={name}>
                    {name === "body" && isGraphql(draft)
                      ? t("graphql-tab-query")
                      : t(`request-tab-${name}`)}
                    {name === "params" && <Count value={count(http?.params)} />}
                    {name === "headers" && <Count value={count(draft.headers)} />}
                  </TabsTrigger>
                ))}
              </TabsList>
              {http && (
                <TabsContent value="params" className="flex flex-col gap-4 p-3">
                  <KeyValueTable
                    label={t("request-tab-params")}
                    rows={http.params ?? []}
                    onChange={(params) =>
                      editHttp((d) => ({ ...d, params, url: urlWithParams(d.url, params) }))
                    }
                  />
                  {!!http.pathParams?.length && (
                    <div className="flex flex-col gap-2">
                      <h2 className="font-semibold">{t("request-tab-path")}</h2>
                      <KeyValueTable
                        fixed
                        label={t("request-tab-path")}
                        rows={http.pathParams}
                        onChange={(pathParams) => editHttp((d) => ({ ...d, pathParams }))}
                      />
                    </div>
                  )}
                </TabsContent>
              )}
              <TabsContent value="headers" className="flex flex-col gap-4 p-3">
                <KeyValueTable
                  label={t("request-tab-headers")}
                  suggestions={COMMON_HEADERS}
                  rows={draft.headers ?? []}
                  onChange={(headers) => edit((d) => ({ ...d, headers }))}
                />
                <ImplicitHeaders collectionId={collectionId} path={path} draft={draft} />
              </TabsContent>
              <TabsContent value="body" className="flex flex-col">
                <BodyTab
                  collectionId={collectionId}
                  path={path}
                  draft={draft}
                  answeredId={response.phase === "done" ? execId : undefined}
                  edit={edit}
                />
              </TabsContent>
              {!isSoap(draft) && (
                <TabsContent value="scripts" className="flex flex-col">
                  <ScriptsTab
                    collectionId={collectionId}
                    scripts={draft.scripts}
                    onChange={(scripts) => edit((d) => ({ ...d, scripts }))}
                  />
                </TabsContent>
              )}
              {!isSoap(draft) && (
                <TabsContent value="auth">
                  <AuthTab
                    collectionId={collectionId}
                    path={path}
                    draft={draft}
                    onChange={(auth) => edit((d) => (isSoap(d) ? d : { ...d, auth }))}
                  />
                </TabsContent>
              )}
              <TabsContent value="settings">
                <SettingsTab
                  settings={draft.settings}
                  onChange={(value) =>
                    edit((d) => {
                      const next = { ...d, settings: value };
                      if (!value) delete next.settings;
                      return next;
                    })
                  }
                />
              </TabsContent>
              <TabsContent value="docs">
                <CodeEditor
                  label={t("request-docs")}
                  value={draft.docs ?? ""}
                  onChange={(docs) => edit((d) => ({ ...d, docs }))}
                />
              </TabsContent>
            </Tabs>
          </Pane>
        </Panel>
        <PanelHandle
          orientation={stacked ? "vertical" : "horizontal"}
          aria-label={t("request-split-label")}
        />
        <Panel
          id="response"
          className="flex"
          defaultSize={split.size}
          minSize={140}
          // Enregistrée en pixels : en proportion, elle rétrécirait à chaque ouverture, quand
          // les variables de l'URL s'affichent au-dessus.
          groupResizeBehavior="preserve-pixel-size"
          onResize={({ inPixels }) => {
            if (inPixels > 0) onSplitResize(Math.round(inPixels));
          }}
        >
          <ResponsePane
            state={response}
            execId={execId}
            reports={reports}
            onAssertion={
              isSoap(draft)
                ? undefined
                : (code) =>
                    edit((d) => {
                      if (isSoap(d)) return d;
                      const before = d.scripts?.postResponse?.trimEnd();
                      const postResponse = before ? `${before}\n${code}` : code;
                      return { ...d, scripts: { ...d.scripts, postResponse } };
                    })
            }
            onSnapshot={(id, meta, name, ignore) =>
              transport.snapshotSave(collectionId, path, name, id, meta as JsonValue, ignore)
            }
          />
        </Panel>
      </PanelGroup>

      {dialog === "variables" && (
        <VariablesDialog collectionId={collectionId} onClose={() => setDialog(undefined)} />
      )}
      {dialog === "diagnostics" && (
        <DiagnosticsDialog collectionId={collectionId} onClose={() => setDialog(undefined)} />
      )}
      {dialog === "codegen" && (
        <CodegenDialog
          collectionId={collectionId}
          path={path}
          draft={draft}
          onClose={() => setDialog(undefined)}
        />
      )}
      {missingSecret && (
        <SecretPromptDialog
          collectionId={collectionId}
          envId={environment?.id ?? "collection"}
          name={missingSecret}
          onClose={run.dismissSecret}
          onSaved={sendNow}
        />
      )}
      {confirming && (
        <Dialog title={t("variables-protected-confirm-title")} onClose={() => setConfirming(false)}>
          <p>{t("variables-protected-confirm-body", { name: environment?.name ?? "" })}</p>
          <DialogActions>
            <Button onClick={() => setConfirming(false)}>{t("request-cancel")}</Button>
            <Button variant="primary" onClick={sendNow}>
              {t("request-send")}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </div>
  );
}

function Count({ value }: { value: number }) {
  return value > 0 ? <span className="text-[0.85em] text-accent">{value}</span> : null;
}

/** Rappel permanent tant que la requête, ou ce dont elle hérite, ne vérifie pas TLS. */
function UnverifiedTls({
  collectionId,
  path,
  draft,
}: {
  collectionId: string;
  path: string;
  draft: AnyRequestDraft;
}) {
  const { i18n, transport, settings } = useApp();
  const defaults = useSignal(settings.effective);
  const [verified, setVerified] = useState(true);
  const own = draft.settings?.verifyTls;
  useEffect(() => {
    let live = true;
    transport
      .requestVerifiesTls(collectionId, path, draft)
      .then((value) => live && setVerified(value))
      .catch(ignore);
    return () => {
      live = false;
    };
    // Seul ce réglage du brouillon change la réponse : inutile d'interroger à chaque frappe.
    // oxlint-disable-next-line react-hooks/exhaustive-deps
  }, [transport, collectionId, path, own, defaults]);
  if (verified) return null;
  return (
    <p role="status" className="flex items-center gap-1.5 text-warning">
      <Icon name="status.unverified" />
      {i18n.t("request-tls-unverified")}
    </p>
  );
}

/** En-têtes ajoutés par le cœur à l'envoi, recalculés pendant la frappe. */
function ImplicitHeaders({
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
  const [headers, setHeaders] = useState<readonly ImplicitHeader[]>([]);
  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      transport
        .requestImplicitHeaders(collectionId, path, draft)
        .then((list) => live && setHeaders(list))
        .catch(ignore);
    }, 200);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [transport, collectionId, path, draft]);
  if (headers.length === 0) return null;
  return (
    <section className="flex flex-col gap-1 text-fg-muted">
      <h2 className="font-semibold">{t("request-headers-implicit")}</h2>
      <p>{t("request-headers-implicit-hint")}</p>
      <dl className="grid grid-cols-[minmax(120px,1fr)_2fr] gap-x-4">
        {headers.map((header) => (
          <div key={header.name} className="contents">
            <dt className="truncate py-1">{header.name}</dt>
            <dd className="truncate py-1">{header.value ?? t("request-header-computed")}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}
