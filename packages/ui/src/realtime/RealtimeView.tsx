import { useRef, useState, type KeyboardEvent } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { EnvironmentSelect, ProtectedConfirm } from "../environments/EnvironmentSelect";
import { CallStatus } from "../grpc/CallStatus";
import { GrpcPanel } from "../grpc/GrpcPanel";
import { Icon } from "../icons";
import { McpPanel, McpProcess } from "../mcp/McpPanel";
import { PublishComposer, Subscriptions } from "../mqtt/MqttPanel";
import { useSignal } from "../reactive";
import { AuthTab } from "../request/AuthTab";
import { BodyTab } from "../request/BodyTab";
import { useRevealField } from "../request/useRevealField";
import { KeyValueTable } from "../request/KeyValueTable";
import { COMMON_HEADERS, COMMON_METHODS, withDocs, type AnyRequestDraft } from "../request/model";
import { formatMs } from "../request/response";
import type { Run } from "../request/runs";
import { ScriptConsole } from "../request/ScriptConsole";
import { UrlVariables } from "../request/UrlVariables";
import {
  fullUrl,
  listedParams,
  paramsFromUrl,
  syncPathParams,
  urlWithParams,
} from "../request/url";
import type { SaveState } from "../request/useRequest";
import { RichText } from "../richtext/RichText";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Select } from "../ui/field";
import { Pane } from "../ui/pane";
import { Panel, PanelGroup, PanelHandle } from "../ui/resizable";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import type { RequestSplit } from "../uiState";
import { EmitComposer, MessageComposer } from "./Composer";
import { Journal } from "./Journal";
import { assemble, createLive, isOpen, type LiveState } from "./live";
import {
  OPTIONS,
  readPath,
  STOMP_OPTIONS,
  type GrpcDraft,
  type Protocol,
  type RealtimeDraft,
} from "./model";
import { OptionsForm } from "./OptionsForm";
import { RealtimeScripts } from "./RealtimeScripts";
import { Sessions } from "./Sessions";
import { StompSubscriptions } from "./StompSubscriptions";
import { ErrorText } from "../ui/notice";

const TABS: Record<Protocol, readonly string[]> = {
  ws: ["message", "subscriptions", "params", "headers", "auth", "scripts", "options", "docs"],
  sse: ["params", "headers", "auth", "body", "scripts", "options", "docs"],
  sio: ["message", "params", "headers", "auth", "scripts", "options", "docs"],
  graphql: ["body", "headers", "auth", "options", "docs"],
  grpc: ["message", "metadata", "auth", "scripts", "options", "docs"],
  mqtt: ["message", "subscriptions", "scripts", "options", "docs"],
  mcp: ["message", "process", "headers", "auth", "options", "docs"],
};

/** Poignée de main : demande, réponse et temps. */
function HandshakeDetails({ state }: { state: LiveState }) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  const { handshake } = state;
  if (!handshake) return <p className="p-3 text-fg-muted">{t("realtime-handshake-empty")}</p>;
  const headers = (label: string, list: typeof handshake.headers) => (
    <section className="flex flex-col gap-1">
      <h2 className="font-semibold">{t(label)}</h2>
      <dl className="grid grid-cols-[max-content_1fr] gap-x-4 font-editor select-text">
        {list.map(({ name, value }, index) => (
          <div key={index} className="contents">
            <dt className="text-fg-muted">{name}</dt>
            <dd className="break-all">{value}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
  return (
    <div className="flex flex-col gap-4 p-3">
      <p className="break-all select-text">
        {handshake.url}
        {" · "}
        {handshake.status} {handshake.reason}
        {handshake.protocol && ` · ${handshake.protocol}`}
        {handshake.compressed && ` · ${t("realtime-compressed")}`}
        {` · ${formatMs(handshake.timings.total ?? 0, language)}`}
      </p>
      {headers("realtime-handshake-request", handshake.requestHeaders)}
      {headers("realtime-handshake-response", handshake.headers)}
      {handshake.body && <pre className="whitespace-pre-wrap select-text">{handshake.body}</pre>}
    </div>
  );
}

/** Éditeur et session d'un fichier WebSocket, SSE, Socket.IO, gRPC, MQTT ou MCP, ou d'une subscription GraphQL. */
export default function RealtimeView({
  protocol,
  collectionId,
  path,
  run,
  draft: anyDraft,
  edit: editAny,
  save,
  saveState,
  saveError,
  split,
  onSplitToggle,
  onSplitResize,
}: {
  protocol: Protocol;
  collectionId: string;
  path: string;
  run: Run;
  draft: AnyRequestDraft;
  edit(change: (draft: AnyRequestDraft) => AnyRequestDraft): void;
  save(): Promise<void>;
  saveState: SaveState;
  saveError?: CoreError;
  split: RequestSplit;
  onSplitToggle(): void;
  onSplitResize(size: number): void;
}) {
  const { i18n, transport, settings, environments: all, collections, navigation } = useApp();
  const { t } = i18n;
  const draft = anyDraft as unknown as RealtimeDraft;
  const edit = (change: (d: RealtimeDraft) => RealtimeDraft) =>
    editAny((d) => change(d as unknown as RealtimeDraft) as unknown as AnyRequestDraft);
  // La session appartient à l'envoi de l'onglet : elle est fermée avec lui.
  const [live] = useState(() => run.session(() => createLive(transport, collectionId)));
  const state = useSignal(live.state);
  const environment = useSignal(all.get(collectionId).state)?.environments.find((e) => e.active);
  const [confirming, setConfirming] = useState(false);
  const [error, setError] = useState<CoreError>();

  const stdio = protocol === "mcp" && draft.transport !== "http";
  // L'adresse d'un broker et la commande d'un serveur ont leur propre clé.
  const addressKey = protocol === "mqtt" ? "broker" : stdio ? "command" : "url";
  const stomp = protocol === "ws" ? draft.stomp : undefined;
  const tabs = TABS[protocol].filter(
    (name) =>
      (protocol !== "mcp" || !(stdio ? ["headers", "auth"] : ["process"]).includes(name)) &&
      (name !== "subscriptions" || protocol === "mqtt" || !!stomp),
  );
  const [chosenTab, setTab] = useState<string>();
  // Un onglet peut disparaître avec un réglage (transport MCP, STOMP).
  const tab = tabs.find((name) => name === chosenTab) ?? tabs[0]!;
  const root = useRef<HTMLDivElement>(null);
  useRevealField(draft.id, tabs, setTab, root);
  // Un abonnement dont l'accusé est à donner à la main.
  const manual = stomp?.subscriptions?.some(
    (s) => s.ack && s.ack !== "auto" && s.autoAck === false,
  );
  const typed = String(draft[addressKey] ?? "");
  const address = addressKey === "url" ? fullUrl(typed, draft.params) : typed;
  const active = isOpen(state.phase);
  const open = state.phase === "open";
  const connect = () => {
    setConfirming(false);
    live.open(path, draft);
  };
  const tryConnect = () => {
    if (active) return;
    const ask = settings.get<boolean>("general.confirmations.sendProtected") !== false;
    if (environment?.protected && ask) setConfirming(true);
    else connect();
  };
  const approve = () =>
    void transport
      .collectionTrust(collectionId, true)
      .then(() => collections.refresh())
      .catch((reason: CoreError) => setError(reason));
  const onKeyDown = (e: KeyboardEvent) => {
    if (!e.ctrlKey || !e.currentTarget.contains(e.target as Node)) return;
    if (e.key.toLowerCase() === "s") void save();
    else if (e.key === "Enter" && !active) tryConnect();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  const stacked = split.orientation === "horizontal";
  const shownError = error ?? saveError ?? state.error;
  const path_ = readPath(draft, "sse.assemble");
  const assembled = typeof path_ === "string" && path_ ? assemble(state.events, path_) : undefined;
  const composer = {
    collectionId,
    path,
    draft,
    edit,
    canSend: open && !state.archived,
    onSend: live.send,
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col" onKeyDownCapture={onKeyDown}>
      <Pane className="shrink-0 gap-2 border-b border-border p-3">
        <div className="flex items-center gap-2">
          <h1 className="min-w-0 truncate font-semibold">{draft.name}</h1>
          <span
            role="status"
            className={cn("flex-1 text-fg-muted", saveState === "error" && "text-danger")}
          >
            {t(
              saveState === "saved"
                ? "request-saved"
                : saveState === "error"
                  ? "request-save-error"
                  : "request-saving",
            )}
          </span>
          <EnvironmentSelect collectionId={collectionId} onError={setError} />
          {protocol !== "mqtt" && protocol !== "mcp" && (
            <Button
              variant="ghost"
              size="icon"
              aria-label={t("codegen-title")}
              title={t("codegen-title")}
              onClick={() => navigation.showSection("code")}
            >
              <Icon name="action.code" />
            </Button>
          )}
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
            {protocol === "sse" ? (
              <Select
                className="h-full rounded-r-none border-0 font-bold"
                aria-label={t("request-method")}
                value={draft.method ?? "GET"}
                onChange={(e) => edit((d) => ({ ...d, method: e.target.value }))}
              >
                {COMMON_METHODS.map((method) => (
                  <option key={method} value={method}>
                    {method}
                  </option>
                ))}
              </Select>
            ) : protocol === "mcp" ? (
              <Select
                className="h-full rounded-r-none border-0"
                aria-label={t("mcp-transport")}
                disabled={active}
                value={stdio ? "stdio" : "http"}
                onChange={(e) =>
                  edit((d) => ({ ...d, transport: e.target.value as RealtimeDraft["transport"] }))
                }
              >
                {(["stdio", "http"] as const).map((name) => (
                  <option key={name} value={name}>
                    {t(`mcp-transport-${name}`)}
                  </option>
                ))}
              </Select>
            ) : (
              <Icon name={`protocol.${protocol}`} className="mx-3 text-fg-muted" />
            )}
            <input
              data-address
              className="h-full min-w-0 flex-1 rounded-r-md bg-transparent px-3 font-editor outline-none"
              aria-label={t(stdio ? "mcp-command" : "request-url")}
              spellCheck={false}
              autoComplete="off"
              value={address}
              onChange={({ target: { value: url } }) =>
                edit((d) => ({
                  ...d,
                  [addressKey]: url,
                  ...(["graphql", "grpc", "mqtt", "mcp"].includes(protocol)
                    ? {}
                    : { params: paramsFromUrl(url, listedParams(d.url, d.params)) }),
                  ...(protocol === "sse" ? { pathParams: syncPathParams(url, d.pathParams) } : {}),
                }))
              }
            />
          </div>
          <span role="status" className={cn("text-fg-muted", open && "text-success")}>
            {t(`realtime-state-${state.phase}`)}
          </span>
          {protocol === "mqtt" && open && !!readPath(draft, "will.topic") && (
            <Button className="h-9" title={t("mqtt-cut-hint")} onClick={() => live.stop(4000)}>
              {t("mqtt-cut")}
            </Button>
          )}
          {active ? (
            <Button className="h-9 min-w-28" onClick={() => live.stop()}>
              {t(protocol === "grpc" ? "grpc-cancel" : "realtime-disconnect")}
            </Button>
          ) : (
            <Button variant="primary" className="h-9 min-w-28" onClick={tryConnect}>
              <Icon name="action.send" />
              {t(protocol === "grpc" ? "grpc-call" : "realtime-connect")}
            </Button>
          )}
        </div>
        <UrlVariables collectionId={collectionId} path={path} url={address} />
        <ErrorText error={[state.error, saveError, error]} />
        {shownError?.code === "mcp-untrusted" && (
          <Button className="self-start" onClick={approve}>
            {t("mcp-approve")}
          </Button>
        )}
      </Pane>
      <PanelGroup
        key={split.orientation}
        orientation={stacked ? "vertical" : "horizontal"}
        className="min-h-0 flex-1"
      >
        <Panel id="request" minSize={140} className="flex">
          <Pane className="flex-1">
            <Tabs ref={root} value={tab} onValueChange={setTab}>
              <TabsList aria-label={t("request-tabs")} className="border-b border-border px-1">
                {tabs.map((name) => (
                  <TabsTrigger key={name} value={name}>
                    {t(
                      name === "process"
                        ? "mcp-tab-process"
                        : ["message", "options", "metadata", "subscriptions"].includes(name)
                          ? `realtime-tab-${name}`
                          : name === "body" && protocol === "graphql"
                            ? "graphql-tab-query"
                            : `request-tab-${name}`,
                    )}
                  </TabsTrigger>
                ))}
              </TabsList>
              <TabsContent value="message">
                {protocol === "ws" && <MessageComposer {...composer} />}
                {protocol === "sio" && <EmitComposer {...composer} />}
                {protocol === "mqtt" && <PublishComposer {...composer} />}
                {protocol === "mcp" && <McpPanel {...composer} state={state} />}
                {protocol === "grpc" && (
                  <GrpcPanel
                    collectionId={collectionId}
                    path={path}
                    draft={anyDraft as unknown as GrpcDraft}
                    edit={(change) =>
                      editAny(
                        (d) => change(d as unknown as GrpcDraft) as unknown as AnyRequestDraft,
                      )
                    }
                    state={state}
                    onSend={live.send}
                  />
                )}
              </TabsContent>
              {stdio && (
                <TabsContent value="process">
                  <McpProcess draft={draft} edit={edit} />
                </TabsContent>
              )}
              {protocol === "mqtt" && (
                <TabsContent value="subscriptions">
                  <Subscriptions {...composer} />
                </TabsContent>
              )}
              {stomp && (
                <TabsContent value="subscriptions">
                  <StompSubscriptions {...composer} />
                </TabsContent>
              )}
              {protocol === "grpc" && (
                <TabsContent value="metadata" className="p-3">
                  <KeyValueTable
                    label={t("realtime-tab-metadata")}
                    rows={(anyDraft as unknown as GrpcDraft).metadata ?? []}
                    onChange={(metadata) => edit((d) => ({ ...d, metadata }))}
                  />
                </TabsContent>
              )}
              <TabsContent value="params" className="flex flex-col gap-4 p-3">
                <KeyValueTable
                  noun="param"
                  label={t("request-tab-params")}
                  rows={listedParams(typed, draft.params)}
                  onChange={(params) =>
                    edit((d) => ({ ...d, params, url: urlWithParams(d.url, params) }))
                  }
                />
                {!!draft.pathParams?.length && (
                  <KeyValueTable
                    fixed
                    label={t("request-tab-path")}
                    rows={draft.pathParams}
                    onChange={(pathParams) => edit((d) => ({ ...d, pathParams }))}
                  />
                )}
              </TabsContent>
              <TabsContent value="headers" className="p-3">
                <KeyValueTable
                  noun="header"
                  label={t("request-tab-headers")}
                  suggestions={COMMON_HEADERS}
                  rows={draft.headers ?? []}
                  onChange={(headers) => edit((d) => ({ ...d, headers }))}
                />
              </TabsContent>
              <TabsContent value="auth">
                <AuthTab
                  collectionId={collectionId}
                  path={path}
                  draft={anyDraft}
                  onChange={(auth) => edit((d) => ({ ...d, auth }))}
                />
              </TabsContent>
              {(protocol === "sse" || protocol === "graphql") && (
                <TabsContent value="body" className="flex flex-col">
                  <BodyTab
                    collectionId={collectionId}
                    path={path}
                    draft={anyDraft}
                    edit={editAny}
                  />
                </TabsContent>
              )}
              <TabsContent value="scripts">
                <RealtimeScripts
                  scripts={draft.scripts}
                  named={protocol !== "ws" || !!stomp}
                  onChange={(scripts) => edit((d) => ({ ...d, scripts }))}
                />
              </TabsContent>
              <TabsContent value="options">
                <OptionsForm
                  fields={stomp ? [...STOMP_OPTIONS, ...OPTIONS[protocol]] : OPTIONS[protocol]}
                  draft={draft}
                  edit={edit}
                />
              </TabsContent>
              <TabsContent value="docs">
                <RichText
                  className="p-3"
                  label={t("request-docs")}
                  add={t("description-add")}
                  collectionId={collectionId}
                  value={draft.docs ?? ""}
                  onChange={(docs) => edit((d) => withDocs(d, docs))}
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
          groupResizeBehavior="preserve-pixel-size"
          onResize={({ inPixels }) => {
            if (inPixels > 0) onSplitResize(Math.round(inPixels));
          }}
        >
          <Pane className="flex-1">
            <Tabs defaultValue="messages">
              <TabsList aria-label={t("realtime-output")} className="border-b border-border px-1">
                {["messages", ...(assembled === undefined ? [] : ["assembled"])].map((name) => (
                  <TabsTrigger key={name} value={name}>
                    {t(`realtime-tab-${name}`)}
                  </TabsTrigger>
                ))}
                {["handshake", "console", "sessions"].map((name) => (
                  <TabsTrigger key={name} value={name}>
                    {t(`realtime-tab-${name}`)}
                  </TabsTrigger>
                ))}
              </TabsList>
              <TabsContent value="messages" className="flex flex-col">
                {protocol === "grpc" && <CallStatus events={state.events} />}
                <div className="min-h-0 flex-1">
                  <Journal
                    state={state}
                    onClear={live.clear}
                    onAcknowledge={
                      manual && composer.canSend
                        ? (seq, accept) => live.send({ kind: accept ? "ack" : "nack", value: seq })
                        : undefined
                    }
                  />
                </div>
              </TabsContent>
              {assembled !== undefined && (
                <TabsContent value="assembled">
                  <p className="p-3 whitespace-pre-wrap select-text">{assembled}</p>
                </TabsContent>
              )}
              <TabsContent value="handshake">
                <HandshakeDetails state={state} />
              </TabsContent>
              <TabsContent value="console" className="p-3">
                <ScriptConsole reports={state.reports} />
              </TabsContent>
              <TabsContent value="sessions">
                <Sessions
                  collectionId={collectionId}
                  itemId={draft.id}
                  revision={state.phase}
                  onShow={live.show}
                  onReplay={
                    ["sse", "graphql", "mcp"].includes(protocol) || active
                      ? undefined
                      : (session) => live.open(path, draft, session.id ?? undefined)
                  }
                />
              </TabsContent>
            </Tabs>
          </Pane>
        </Panel>
      </PanelGroup>
      {confirming && environment && (
        <ProtectedConfirm
          environment={environment.name}
          onConfirm={connect}
          onClose={() => setConfirming(false)}
        />
      )}
    </div>
  );
}
