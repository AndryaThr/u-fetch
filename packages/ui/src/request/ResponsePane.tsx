import { lazy, Suspense, useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import type {
  BodyFormat,
  CoreError,
  Event as RealtimeEvent,
  JsonValue,
  LinesInfo,
  LlmReply,
  PagePreview,
  ResponseMeta,
  ScriptReport,
  Visualizer,
  XmlResponse,
} from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { themeCues } from "../theme/apply";
import { Button } from "../ui/button";
import { Pane, PaneHeader } from "../ui/pane";
import { cn } from "../ui/cn";
import { Empty } from "../ui/empty";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import { CodeEditor, type EditorLanguage } from "./CodeEditor";
import {
  bodyPath,
  formatMs,
  formatSize,
  HEX_ROW,
  hexDump,
  linesPath,
  statusColor,
  type ResponseViewState,
} from "./response";
import { PathTools, SnapshotDialog } from "./responseTools";
import { ScriptConsole } from "./ScriptConsole";
import { ImageView, MAX_FILE_PREVIEW } from "./FilePreview";
import { PageView } from "./PageView";
import {
  FileCard,
  Receiving,
  ReceptionNotice,
  TimeoutButton,
  type ReceptionActions,
} from "./Receiving";
import type { RunState } from "./runs";
import { VirtualViewer } from "./VirtualViewer";
import { VisualizerView } from "./VisualizerView";
import { FaultView, XmlTree } from "./XmlResponse";
import { Menu, MenuItem, MenuSeparator } from "../ui/menu";
import { ErrorDetails, ErrorText } from "../ui/notice";
import {
  displayOf,
  editorDisplayOf,
  FormatMenu,
  formatOf,
  type ResponseDisplay,
} from "./ResponseFormat";

const ResponseEvents = lazy(() => import("../realtime/ResponseEvents"));
const LlmReplyView = lazy(() => import("../llm/LlmReplyView"));
const InspectionView = lazy(() => import("./InspectionView"));
const PdfView = lazy(() => import("./PdfView"));

/** Octets lus d'un body affiché en entier ; au-delà du seuil, visualiseur virtuel. */
const MAX_PREVIEW = 1_000_000;
/** Au-delà, le presse-papiers fige l'application : il faut enregistrer. */
const MAX_COPIED = 32 * 1024 * 1024;

const MODES = ["pretty", "raw", "hex", "preview"] as const;
type Mode = (typeof MODES)[number];

const contentType = (meta: ResponseMeta) =>
  meta.headers.find((h) => h.name.toLowerCase() === "content-type")?.value.toLowerCase() ?? "";

function languageOf(type: string): EditorLanguage | undefined {
  if (type.includes("json")) return "json";
  if (type.includes("html")) return "html";
  // `multipart/related` : enveloppe SOAP dont le cœur a retiré les pièces jointes.
  if (type.includes("xml") || type.startsWith("multipart/related")) return "xml";
  return type.includes("javascript") ? "javascript" : undefined;
}

/** Taille à partir de laquelle un body s'affiche par fenêtres. */
function useThreshold(): number {
  const { settings } = useApp();
  return (settings.get<number>("response.virtualThresholdMb") ?? 5) * 1024 * 1024;
}

interface ResponseActions {
  /** Ajoute une assertion au script post-réponse ; absent sans scripts. */
  onAssertion?(code: string): void;
  /** Attend le schéma de cette réponse (`expect.schema`) ; absent sans attentes. */
  onSchema?(schema: JsonValue | undefined): void;
  /** La requête attend déjà un schéma : on peut le retirer. */
  hasSchema?: boolean;
  /** Ajoute la réponse d'un modèle à la conversation. */
  onContinue?(reply: LlmReply): void;
  onSnapshot(execId: number, meta: ResponseMeta, name: string, ignore: string[]): Promise<string>;
  /** Charge les images, styles et polices d'une page ; `null` si rien ne l'a demandé. */
  onPage(execId: number, url: string, type: string, asked: boolean): Promise<PagePreview | null>;
  reception: ReceptionActions;
}

/** Dernière réponse : état de l'envoi, puis corps, en-têtes, cookies, temps et tests. */
export function ResponsePane({
  state,
  execId,
  reports,
  onAssertion,
  onSchema,
  hasSchema,
  onContinue,
  onSnapshot,
  onPage,
  reception,
  saving,
  notice,
  onCancel,
}: ResponseActions & {
  state: ResponseViewState;
  execId?: number;
  saving?: RunState["saving"];
  notice?: CoreError;
  onCancel(): void;
  reports: readonly ScriptReport[];
}) {
  const { t, error } = useApp().i18n;
  const blocked = reports.some((report) => report.blocked);
  return (
    <Pane className="flex-1" aria-label={t("request-response")}>
      {blocked && <p className="px-3 pt-2 text-warning">{t("scripts-blocked")}</p>}
      {state.phase === "idle" && (
        <Empty illustration="no-response" text={t("request-response-empty")} />
      )}
      {state.events && state.phase !== "done" ? (
        <>
          <p
            role={state.phase === "failed" ? "alert" : "status"}
            className={cn("px-3 pt-2 text-fg-muted", state.phase === "failed" && "text-danger")}
          >
            {state.phase === "failed" && state.error && error(state.error)}
            {state.phase === "sending" && t("request-response-streaming")}
            {state.phase === "cancelled" && t("request-response-cancelled")}
          </p>
          <div className="min-h-0 flex-1">
            {state.text === undefined ? (
              <EventsView events={state.events} />
            ) : (
              <Suspense fallback={null}>
                <div className="h-full overflow-auto">
                  <LlmReplyView text={state.text} />
                </div>
              </Suspense>
            )}
          </div>
        </>
      ) : (
        <>
          {state.phase === "sending" && (
            <Receiving state={state} saving={saving} {...reception} onCancel={onCancel} />
          )}
          {state.phase === "cancelled" && (
            <Empty illustration="no-response" text={t("request-response-cancelled")} />
          )}
          {state.phase === "failed" && (
            <div role="alert" className="flex min-h-0 flex-1 flex-col">
              <Empty illustration="offline" text={state.error ? error(state.error) : ""}>
                {state.error?.code === "http-timeout" && (
                  <TimeoutButton onTimeout={reception.onTimeout} />
                )}
                {state.error && <ErrorDetails errors={[state.error]} />}
              </Empty>
            </div>
          )}
        </>
      )}
      {state.phase === "done" && state.meta && (
        <Done
          key={execId}
          reception={reception}
          saving={saving}
          notice={notice}
          meta={state.meta}
          events={state.events}
          execId={execId}
          reports={reports}
          onAssertion={onAssertion}
          onSchema={onSchema}
          hasSchema={hasSchema}
          onContinue={onContinue}
          onSnapshot={onSnapshot}
          onPage={onPage}
        />
      )}
    </Pane>
  );
}

function EventsView({ events }: { events: readonly RealtimeEvent[] }) {
  return (
    <Suspense fallback={null}>
      <ResponseEvents events={events} />
    </Suspense>
  );
}

function Done({
  meta,
  events,
  execId,
  reports,
  onAssertion,
  onSchema,
  hasSchema,
  onContinue,
  onSnapshot,
  onPage,
  reception,
  saving,
  notice,
}: ResponseActions & {
  saving?: RunState["saving"];
  notice?: CoreError;
  meta: ResponseMeta;
  events?: readonly RealtimeEvent[];
  execId?: number;
  reports: readonly ScriptReport[];
}) {
  const { i18n, settings, transport, language } = useApp();
  const { t } = i18n;
  const preferred = settings.get<string>("response.defaultView") ?? "pretty";
  const cues = useSignal(themeCues);
  const statusShape = cues.shapes[`status.${Math.floor(meta.status / 100)}xx`];
  const [saveError, setSaveError] = useState<CoreError>();
  const [toolsOpen, setToolsOpen] = useState(
    preferred === "table" && languageOf(contentType(meta)) === "json",
  );
  const [xpath, setXpath] = useState<string>();
  const threshold = useThreshold();
  const isXml = languageOf(contentType(meta)) === "xml";
  const [xml, setXml] = useState<XmlResponse | null>();
  // Une grande réponse ne s'affiche que par fenêtres : ni arbre ni JSON.
  const readable = isXml && (meta.size ?? 0) <= threshold ? execId : undefined;
  useEffect(() => {
    if (readable === undefined) return;
    let live = true;
    transport
      .responseXml(readable)
      .catch(() => null)
      .then((value) => live && setXml(value));
    return () => {
      live = false;
    };
  }, [transport, readable]);
  const [snapshotOpen, setSnapshotOpen] = useState(false);
  const [page, setPage] = useState<PagePreview>();
  const tests = reports.flatMap((report) => report.tests);
  const errors = reports.flatMap((report) => report.errors);
  const visualizer = reports.reduceRight<Visualizer | undefined>(
    (found, report) => found ?? report.visualizer ?? undefined,
    undefined,
  );
  const messages = reports.reduce(
    (sum, { logs, sent, errors: failures }) => sum + logs.length + sent.length + failures.length,
    0,
  );
  const cookies = meta.setCookies.length
    ? meta.setCookies
    : meta.headers.filter((h) => h.name.toLowerCase() === "set-cookie");
  const passed = tests.filter((test) => test.passed).length;
  const facts = [
    formatMs(meta.timings.total ?? 0, language),
    formatSize(meta.size ?? 0, language),
    meta.version,
    meta.redirects ? t("request-response-redirects", { count: meta.redirects }) : undefined,
  ].filter(Boolean);

  const type = contentType(meta);
  const extension = languageOf(type) ?? (type.startsWith("text/") ? "txt" : "bin");
  const [display, setDisplay] = useState(() => displayOf(settings));
  const run = (action: () => Promise<unknown>) => {
    setSaveError(undefined);
    action().catch((reason: CoreError) => setSaveError(reason));
  };
  const save = (format: BodyFormat | null) =>
    run(() => transport.responseSave(execId!, meta.fileName, format));
  const copy = (format: BodyFormat | null) =>
    run(async () => {
      if ((meta.size ?? 0) > MAX_COPIED) throw { code: "response-too-large-to-copy", args: {} };
      const text = format
        ? await transport.responseFormatted(execId!, format)
        : await (await transport.readBody(bodyPath(execId!))).text();
      await navigator.clipboard.writeText(text);
      setCopied(true);
    });
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 2000);
    return () => clearTimeout(timer);
  }, [copied]);
  const editorDisplay = useMemo(() => editorDisplayOf(display), [display]);
  const structured = extension === "json" || extension === "xml";

  return (
    <Tabs
      className="uf-anim-appear"
      defaultValue={
        meta.llm
          ? "reply"
          : events
            ? "events"
            : previewOf(type) && !meta.saved
              ? "preview"
              : preferred === "table"
                ? "pretty"
                : preferred
      }
    >
      <PaneHeader className="flex-wrap gap-y-0 pl-1">
        <TabsList aria-label={t("request-response")}>
          {meta.llm && <TabsTrigger value="reply">{t("llm-tab-reply")}</TabsTrigger>}
          {events && (
            <TabsTrigger value="events">
              {t("viewer-tab-events")}
              <span className="text-[0.85em] text-accent">{events.length}</span>
            </TabsTrigger>
          )}
          {visualizer && <TabsTrigger value="visualizer">{t("viewer-tab-visualizer")}</TabsTrigger>}
          <TabsTrigger value="pretty">{t("viewer-tab-pretty")}</TabsTrigger>
          {xml?.fault && (
            <TabsTrigger value="fault">
              <span className="text-danger">{t("viewer-tab-fault")}</span>
            </TabsTrigger>
          )}
          {xml && <TabsTrigger value="tree">{t("viewer-tab-tree")}</TabsTrigger>}
          {xml && <TabsTrigger value="json">{t("viewer-tab-json")}</TabsTrigger>}
          <TabsTrigger value="raw">{t("viewer-tab-raw")}</TabsTrigger>
          <TabsTrigger value="hex">{t("viewer-tab-hex")}</TabsTrigger>
          <TabsTrigger value="preview">{t("viewer-tab-preview")}</TabsTrigger>
          <TabsTrigger value="headers">
            {t("viewer-tab-headers")}
            <span className="text-[0.85em] text-accent">{meta.headers.length}</span>
          </TabsTrigger>
          {cookies.length > 0 && (
            <TabsTrigger value="cookies">{t("viewer-tab-cookies")}</TabsTrigger>
          )}
          <TabsTrigger value="timings">{t("viewer-tab-timings")}</TabsTrigger>
          {execId !== undefined && (
            <TabsTrigger value="inspection">{t("viewer-tab-inspection")}</TabsTrigger>
          )}
          {(tests.length > 0 || errors.length > 0) && (
            <TabsTrigger value="tests">
              {t("viewer-tab-tests")}
              <span
                className={cn(
                  "text-[0.85em]",
                  passed === tests.length && errors.length === 0 ? "text-success" : "text-danger",
                )}
              >
                {`${passed}/${tests.length}`}
              </span>
            </TabsTrigger>
          )}
          {messages > 0 && (
            <TabsTrigger value="console">
              {t("viewer-tab-console")}
              <span className="text-[0.85em] text-accent">{messages}</span>
            </TabsTrigger>
          )}
        </TabsList>
        <p role="status" className="ml-auto flex items-center gap-2 text-fg-muted">
          <strong style={{ color: statusColor(meta.status) }}>
            {statusShape && <span aria-hidden>{`${statusShape} `}</span>}
            {`${meta.status} ${meta.reason}`.trim()}
          </strong>
          <span>{facts.join(" · ")}</span>
          {meta.tlsUnverified && (
            <span
              className="flex items-center gap-1 text-warning"
              title={t("request-tls-unverified")}
            >
              <Icon name="status.unverified" />
              {t("response-tls-unverified")}
            </span>
          )}
        </p>
        {execId !== undefined && (
          <>
            <Button
              variant="ghost"
              size="icon"
              aria-label={t(isXml ? "viewer-xpath" : "viewer-jsonpath")}
              aria-pressed={toolsOpen}
              title={t(isXml ? "viewer-xpath" : "viewer-jsonpath")}
              onClick={() => setToolsOpen(!toolsOpen)}
            >
              <Icon name="action.filter" />
            </Button>
            <Button
              variant="ghost"
              size="icon"
              aria-label={t("snapshot-open")}
              title={t("snapshot-open")}
              onClick={() => setSnapshotOpen(true)}
            >
              <Icon name="action.snapshot" />
            </Button>
          </>
        )}
        <FormatMenu
          display={display}
          structured={structured}
          large={(meta.size ?? 0) > threshold}
          onChange={setDisplay}
          onError={setSaveError}
        />
        {execId !== undefined && (
          <Menu
            trigger={
              <Button
                variant="ghost"
                size="icon"
                aria-label={t("viewer-export")}
                title={t("viewer-export")}
              >
                <Icon name={copied ? "status.done" : "action.export"} />
              </Button>
            }
          >
            {extension !== "bin" && (
              <MenuItem onSelect={() => copy(null)}>{t("viewer-copy-raw")}</MenuItem>
            )}
            {structured && (
              <MenuItem onSelect={() => copy(formatOf(display))}>
                {t("viewer-copy-formatted")}
              </MenuItem>
            )}
            {extension !== "bin" && <MenuSeparator />}
            <MenuItem onSelect={() => save(null)}>{t("viewer-save-raw")}</MenuItem>
            {structured && (
              <MenuItem onSelect={() => save(formatOf(display))}>
                {t("viewer-save-formatted")}
              </MenuItem>
            )}
          </Menu>
        )}
        <span role="status" className="sr-only">
          {copied && t("viewer-copied")}
        </span>
      </PaneHeader>
      <ReceptionNotice meta={meta} notice={notice} {...reception} />
      <ErrorText error={saveError} className="px-3 py-2" />
      {toolsOpen && execId !== undefined && (
        <PathTools
          key={xpath}
          execId={execId}
          xml={isXml}
          start={xpath}
          table={preferred === "table" && !isXml}
          onAssertion={onAssertion}
          onSchema={onSchema}
          hasSchema={hasSchema}
        />
      )}
      {snapshotOpen && execId !== undefined && (
        <SnapshotDialog
          onSave={(name, ignore) => onSnapshot(execId, meta, name, ignore)}
          onClose={() => setSnapshotOpen(false)}
        />
      )}
      {meta.llm && (
        <TabsContent value="reply">
          <Suspense fallback={null}>
            <LlmReplyView text={meta.llm.text} reply={meta.llm} onContinue={onContinue} />
          </Suspense>
        </TabsContent>
      )}
      {events && (
        <TabsContent value="events">
          <EventsView events={events} />
        </TabsContent>
      )}
      {MODES.map((mode) => (
        <TabsContent key={mode} value={mode}>
          <Body
            meta={meta}
            execId={execId}
            mode={mode}
            display={display}
            saving={saving}
            onSave={() => save(null)}
            preview={(html) => (
              <PageView
                html={html}
                url={extension === "html" ? meta.url : undefined}
                page={page}
                load={async (asked) => {
                  const found = await onPage(execId!, meta.url, type, asked);
                  if (found) setPage(found);
                }}
              />
            )}
          />
        </TabsContent>
      ))}
      {xml && (
        <>
          {xml.fault && (
            <TabsContent value="fault" className="p-3">
              <FaultView fault={xml.fault} />
            </TabsContent>
          )}
          <TabsContent value="tree" className="p-3">
            <XmlTree
              nodes={xml.nodes}
              truncated={xml.truncated}
              onPick={(path) => {
                setXpath(path);
                setToolsOpen(true);
              }}
            />
          </TabsContent>
          <TabsContent value="json">
            <CodeEditor
              readOnly
              label={t("viewer-tab-json")}
              language="json"
              value={xml.json}
              display={editorDisplay}
            />
          </TabsContent>
        </>
      )}
      <TabsContent value="headers" className="p-3">
        <Pairs rows={meta.headers.map((h) => [h.name, h.value])} />
      </TabsContent>
      <TabsContent value="cookies" className="p-3">
        <Pairs
          rows={cookies.map(({ value }) => {
            const at = value.indexOf("=");
            return [value.slice(0, at), value.slice(at + 1)];
          })}
        />
      </TabsContent>
      <TabsContent value="timings" className="p-3">
        <Timings meta={meta} />
      </TabsContent>
      {execId !== undefined && (
        <TabsContent value="inspection" className="p-3">
          <Suspense fallback={null}>
            <InspectionView execId={execId} page={page} />
          </Suspense>
        </TabsContent>
      )}
      <TabsContent value="tests" className="flex flex-col gap-1.5 p-3">
        {errors.map((failure, index) => (
          <p key={index} className="text-danger">
            {failure.message || i18n.error({ code: failure.code ?? "script-error", args: {} })}
          </p>
        ))}
        {tests.map((test, index) => (
          <p key={index} className="flex gap-3">
            <strong
              className={cn(
                "w-20 shrink-0",
                test.skipped ? "text-fg-muted" : test.passed ? "text-success" : "text-danger",
              )}
            >
              {t(`viewer-test-${test.skipped ? "skip" : test.passed ? "pass" : "fail"}`)}
            </strong>
            <span>
              {test.name}
              {test.error && <span className="block text-fg-muted">{test.error}</span>}
            </span>
          </p>
        ))}
      </TabsContent>
      {visualizer && (
        <TabsContent value="visualizer" className="p-3">
          <VisualizerView
            visualizer={visualizer}
            title={t("viewer-tab-visualizer")}
            allowedOrigins={visualizer.allowedOrigins ?? []}
          />
        </TabsContent>
      )}
      <TabsContent value="console" className="p-3">
        <ScriptConsole reports={reports} />
      </TabsContent>
    </Tabs>
  );
}

function Pairs({ rows }: { rows: (readonly [string, string])[] }) {
  return (
    <dl data-zone="output" className="grid grid-cols-[minmax(140px,1fr)_3fr] gap-x-4 select-text">
      {rows.map(([name, value], index) => (
        <div key={index} className="contents">
          <dt className="border-b border-border py-1.5 break-words text-fg-muted">{name}</dt>
          <dd className="border-b border-border py-1.5 break-all">{value}</dd>
        </div>
      ))}
    </dl>
  );
}

/** Temps cumulés de libcurl, ramenés à la durée de chaque phase, en cascade. */
function Timings({ meta }: { meta: ResponseMeta }) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  const at = (value: number | null) => value ?? 0;
  const { namelookup, connect, appconnect, starttransfer, total } = meta.timings;
  const end = at(total) || 1;
  // Une phase absente (pas de TLS, connexion réutilisée) vaut 0 : elle est vide.
  const marks = [
    ["dns", 0, at(namelookup), "bg-timing-dns"],
    ["connect", at(namelookup), at(connect), "bg-timing-connect"],
    ["tls", at(connect), at(appconnect), "bg-timing-tls"],
    [
      "wait",
      Math.max(at(namelookup), at(connect), at(appconnect)),
      at(starttransfer),
      "bg-timing-wait",
    ],
    ["download", at(starttransfer), at(total), "bg-timing-download"],
  ] as const;
  const label = {
    dns: "request-response-stage-dns",
    connect: "request-response-stage-connect",
    tls: "request-response-stage-tls",
    wait: "viewer-timing-wait",
    download: "viewer-timing-download",
  };
  return (
    <ul className="flex flex-col gap-2">
      {marks.map(([name, from, to, color]) => {
        const duration = Math.max(0, to - from);
        return (
          <li key={name} className="grid grid-cols-[minmax(140px,1fr)_3fr] items-center gap-4">
            <span>{t(label[name], { ms: formatMs(duration, language) })}</span>
            <span className="h-2 overflow-hidden rounded-full bg-bg-subtle">
              <span
                className={cn("block h-full rounded-full", color)}
                style={{
                  marginLeft: `${Math.min(100, (from / end) * 100)}%`,
                  width: `${Math.min(100, (duration / end) * 100)}%`,
                }}
              />
            </span>
          </li>
        );
      })}
      <li className="pt-1 font-semibold">
        {t("viewer-timing-total", { ms: formatMs(at(total), language) })}
      </li>
    </ul>
  );
}

/** Corps : en entier dans CodeMirror, ou par fenêtres au-delà du seuil. */
interface BodyProps {
  meta: ResponseMeta;
  mode: Mode;
  display: ResponseDisplay;
  /** Contenu de l'aperçu, d'après le texte reçu. */
  preview(text: string): ReactNode;
  saving?: RunState["saving"];
  onSave(): void;
}

/** Aperçu propre à un type de fichier. */
function previewOf(type: string): "image" | "pdf" | undefined {
  if (type.startsWith("image/")) return "image";
  return type.startsWith("application/pdf") ? "pdf" : undefined;
}

const TEXTUAL = /^text\/|json|xml|javascript|yaml|graphql|x-www-form-urlencoded|^multipart\//;
const BINARY = /^(image|audio|video|font)\/|^application\/(pdf|zip|gzip|wasm|x-tar|x-7z|vnd\.)/;

/** Vrai si le body ne se lit pas comme du texte ; `undefined` : pas encore su. */
function useBinary(type: string, execId: number | undefined): boolean | undefined {
  const { transport } = useApp();
  const told = TEXTUAL.test(type) ? false : BINARY.test(type) ? true : undefined;
  const [found, setFound] = useState<boolean>();
  useEffect(() => {
    if (told !== undefined || execId === undefined) return;
    const controller = new AbortController();
    transport
      .readBody(bodyPath(execId, 0, 1024), controller.signal)
      .then((response) => response.arrayBuffer())
      // Le début suffit : un texte n'a pas d'octet nul.
      .then((bytes) => setFound(new Uint8Array(bytes).includes(0)))
      .catch(() => !controller.signal.aborted && setFound(false));
    return () => controller.abort();
  }, [transport, execId, told]);
  return told ?? found;
}

function Body({ execId, ...props }: BodyProps & { execId?: number }) {
  const { t } = useApp().i18n;
  const { meta, mode, display } = props;
  const size = meta.size ?? 0;
  const threshold = useThreshold();
  const type = contentType(meta);
  const binary = useBinary(type, meta.saved || size === 0 ? undefined : execId);
  if (meta.saved) {
    return <FileCard meta={meta} type={type} location={props.saving?.location} />;
  }
  if (size === 0) return <p className="p-3 text-fg-muted">{t("request-response-body-empty")}</p>;
  if (execId === undefined) return null;
  const file = previewOf(type);
  if (mode === "preview" && file && size <= MAX_FILE_PREVIEW) {
    return file === "image" ? (
      <ImageView execId={execId} type={type} name={meta.fileName} />
    ) : (
      <Suspense
        fallback={<p className="p-3 text-fg-muted">{t("request-response-loading-body")}</p>}
      >
        <PdfView execId={execId} />
      </Suspense>
    );
  }
  if (mode === "hex" && size > MAX_PREVIEW) {
    return <LargeHex execId={execId} size={size} display={display} />;
  }
  if (mode !== "hex" && binary === undefined) {
    return <p className="p-3 text-fg-muted">{t("request-response-loading-body")}</p>;
  }
  if (mode !== "hex" && binary) {
    return <FileCard meta={meta} type={type} onSave={props.onSave} />;
  }
  return size > threshold && (mode === "pretty" || mode === "raw") ? (
    <LargeBody execId={execId} mode={mode} display={display} />
  ) : (
    <SmallBody {...props} execId={execId} />
  );
}

/** Dump hexadécimal de tout le body, lu par fenêtres. */
function LargeHex({
  execId,
  size,
  display,
}: {
  execId: number;
  size: number;
  display: ResponseDisplay;
}) {
  const { i18n, transport } = useApp();
  const read = useCallback(
    async (start: number, count: number) => {
      const response = await transport.readBody(bodyPath(execId, start * HEX_ROW, count * HEX_ROW));
      return hexDump(new Uint8Array(await response.arrayBuffer()), start * HEX_ROW).split("\n");
    },
    [transport, execId],
  );
  return (
    <VirtualViewer
      read={read}
      lines={Math.ceil(size / HEX_ROW)}
      label={i18n.t("viewer-tab-hex")}
      display={{ ...display, lineNumbers: false }}
    />
  );
}

function LargeBody({
  execId,
  mode,
  display,
}: {
  execId: number;
  mode: "pretty" | "raw";
  display: ResponseDisplay;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [info, setInfo] = useState<LinesInfo>();
  const [error, setError] = useState<CoreError>();
  const { autoFormat, indent, sortKeys } = display;
  const pretty = mode === "pretty" && autoFormat;
  useEffect(() => {
    let live = true;
    transport
      .responseLines(execId, pretty ? { indent, sortKeys } : null)
      .then((value) => live && setInfo(value))
      .catch((reason: CoreError) => live && setError(reason));
    return () => {
      live = false;
    };
  }, [transport, execId, pretty, indent, sortKeys]);
  const view = info?.view;
  const read = useCallback(
    async (start: number, count: number) => {
      const response = await transport.readBody(linesPath(execId, start, count, view ?? ""));
      return (await response.json()) as string[];
    },
    [transport, execId, view],
  );
  if (error) {
    return (
      <p role="alert" className="p-3 text-danger">
        {i18n.error(error)}
      </p>
    );
  }
  if (!info) return <p className="p-3 text-fg-muted">{t("viewer-indexing")}</p>;
  return (
    <VirtualViewer
      key={info.view}
      read={read}
      lines={info.lines ?? 0}
      label={t(mode === "pretty" ? "viewer-tab-pretty" : "viewer-tab-raw")}
      display={display}
    />
  );
}

function SmallBody({ meta, execId, mode, display, preview }: BodyProps & { execId: number }) {
  const { i18n, language, transport } = useApp();
  const { t } = i18n;
  const size = meta.size ?? 0;
  const [bytes, setBytes] = useState<Uint8Array>();
  const [pretty, setPretty] = useState<string>();
  const { autoFormat, indent, sortKeys } = display;
  const type = contentType(meta);
  // Réponse GraphQL incrémentale, réunie en un seul JSON (plan 45).
  const spoken = type.startsWith("multipart/mixed") ? "json" : languageOf(type);
  // Le cœur met en forme : un grand nombre garde tous ses chiffres.
  const formatted = mode === "pretty" && autoFormat;
  const [error, setError] = useState<string>();
  useEffect(() => {
    if (formatted) {
      let live = true;
      transport.responseFormatted(execId, { indent, sortKeys }).then(
        (value) => live && setPretty(value),
        (reason: CoreError) => live && setError(i18n.error(reason)),
      );
      return () => {
        live = false;
      };
    }
    const controller = new AbortController();
    transport
      .readBody(bodyPath(execId, 0, Math.min(size, MAX_PREVIEW)), controller.signal)
      .then(async (response) => {
        if (!response.ok) throw new Error(String(response.status));
        setBytes(new Uint8Array(await response.arrayBuffer()));
      })
      .catch((reason: unknown) => {
        if (!controller.signal.aborted) {
          setError(reason instanceof Error ? reason.message : String(reason));
        }
      });
    return () => controller.abort();
  }, [transport, i18n, execId, size, formatted, indent, sortKeys]);
  const text = useMemo(() => {
    if (formatted) return pretty ?? "";
    if (!bytes) return "";
    return mode === "hex" ? hexDump(bytes) : new TextDecoder().decode(bytes);
  }, [bytes, mode, pretty, formatted]);
  const editorDisplay = useMemo(() => editorDisplayOf(display), [display]);

  if (error) {
    return (
      <p role="alert" className="p-3 text-danger">
        {t("request-response-body-error", { message: error })}
      </p>
    );
  }
  if (formatted ? pretty === undefined : !bytes)
    return <p className="p-3 text-fg-muted">{t("request-response-loading-body")}</p>;
  return (
    <div className="flex h-full flex-col">
      {!formatted && bytes && bytes.byteLength < size && (
        <p className="px-3 py-1.5 text-warning">
          {t("request-response-truncated", {
            shown: formatSize(bytes.byteLength, language),
            total: formatSize(size, language),
          })}
        </p>
      )}
      <div className="min-h-0 flex-1">
        {mode === "preview" ? (
          preview(text)
        ) : (
          <CodeEditor
            readOnly
            label={t("request-response")}
            language={mode === "pretty" ? spoken : undefined}
            value={text}
            display={editorDisplay}
          />
        )}
      </div>
    </div>
  );
}
