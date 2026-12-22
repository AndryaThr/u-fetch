import { useEffect, useMemo, useState } from "react";
import type { CoreError, LinesInfo, ResponseMeta, ScriptReport } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { Card, CardHeader } from "../ui/card";
import { cn } from "../ui/cn";
import { Empty } from "../ui/empty";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import { CodeEditor, type EditorLanguage } from "./CodeEditor";
import { bodyUrl, formatMs, formatSize, statusColor, type ResponseViewState } from "./response";
import { VirtualViewer } from "./VirtualViewer";

/** Octets lus d'un body affiché en entier ; au-delà du seuil, visualiseur virtuel. */
const MAX_PREVIEW = 1_000_000;

const contentType = (meta: ResponseMeta) =>
  meta.headers.find((h) => h.name.toLowerCase() === "content-type")?.value.toLowerCase() ?? "";

function languageOf(type: string): EditorLanguage | undefined {
  if (type.includes("json")) return "json";
  if (type.includes("html")) return "html";
  if (type.includes("xml")) return "xml";
  return type.includes("javascript") ? "javascript" : undefined;
}

/** Dernière réponse : état de l'envoi, puis corps, en-têtes, cookies, temps et tests. */
export function ResponseCard({
  state,
  execId,
  reports,
}: {
  state: ResponseViewState;
  execId?: number;
  reports: readonly ScriptReport[];
}) {
  const { t, error } = useApp().i18n;
  const blocked = reports.some((report) => report.blocked);
  return (
    <Card className="flex-1" aria-label={t("request-response")}>
      {blocked && <p className="px-3 pt-2 text-warning">{t("scripts-blocked")}</p>}
      {state.phase === "idle" && (
        <Empty illustration="no-response" text={t("request-response-empty")} />
      )}
      {state.phase === "sending" && <Pending state={state} />}
      {state.phase === "cancelled" && (
        <Empty illustration="no-response" text={t("request-response-cancelled")} />
      )}
      {state.phase === "failed" && (
        <div role="alert" className="flex min-h-0 flex-1 flex-col">
          <Empty illustration="offline" text={state.error ? error(state.error) : ""} />
        </div>
      )}
      {state.phase === "done" && state.meta && (
        <Done key={execId} meta={state.meta} execId={execId} reports={reports} />
      )}
    </Card>
  );
}

function Pending({ state }: { state: ResponseViewState }) {
  const { t } = useApp().i18n;
  const { dns, connected, tls } = state.stages;
  const stages = [
    dns !== undefined && t("request-response-stage-dns", { ms: formatMs(dns) }),
    connected !== undefined && t("request-response-stage-connect", { ms: formatMs(connected) }),
    tls !== undefined && t("request-response-stage-tls", { ms: formatMs(tls) }),
    state.progress &&
      t("request-response-progress", {
        down: formatSize(state.progress.down),
        up: formatSize(state.progress.up),
      }),
  ].filter(Boolean);
  return (
    <div role="status" className="flex flex-1 flex-col items-center justify-center gap-2">
      <p className="font-semibold">{t("request-response-sending")}</p>
      <p className="text-fg-muted">{stages.join(" · ")}</p>
    </div>
  );
}

function Done({
  meta,
  execId,
  reports,
}: {
  meta: ResponseMeta;
  execId?: number;
  reports: readonly ScriptReport[];
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [saveError, setSaveError] = useState<CoreError>();
  const tests = reports.flatMap((report) => report.tests);
  const errors = reports.flatMap((report) => report.errors);
  const logs = reports.flatMap((report) => report.logs);
  const cookies = meta.setCookies.length
    ? meta.setCookies
    : meta.headers.filter((h) => h.name.toLowerCase() === "set-cookie");
  const passed = tests.filter((test) => test.passed).length;
  const facts = [
    formatMs(meta.timings.total ?? 0),
    formatSize(meta.size ?? 0),
    meta.version,
    meta.redirects ? t("request-response-redirects", { count: meta.redirects }) : undefined,
  ].filter(Boolean);

  const save = () => {
    if (execId === undefined) return;
    const type = contentType(meta);
    const extension = languageOf(type) ?? (type.startsWith("text/") ? "txt" : "bin");
    setSaveError(undefined);
    transport
      .responseSave(execId, `response.${extension === "javascript" ? "js" : extension}`)
      .catch((reason: CoreError) => setSaveError(reason));
  };

  return (
    <Tabs defaultValue="pretty">
      <CardHeader className="flex-wrap py-1.5">
        <TabsList aria-label={t("request-response")}>
          <TabsTrigger value="pretty">{t("viewer-tab-pretty")}</TabsTrigger>
          <TabsTrigger value="raw">{t("viewer-tab-raw")}</TabsTrigger>
          <TabsTrigger value="headers">
            {t("viewer-tab-headers")}
            <span className="text-[0.85em] text-accent">{meta.headers.length}</span>
          </TabsTrigger>
          {cookies.length > 0 && (
            <TabsTrigger value="cookies">{t("viewer-tab-cookies")}</TabsTrigger>
          )}
          <TabsTrigger value="timings">{t("viewer-tab-timings")}</TabsTrigger>
          {(tests.length > 0 || errors.length > 0 || logs.length > 0) && (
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
        </TabsList>
        <p role="status" className="ml-auto flex items-center gap-2 text-fg-muted">
          <strong style={{ color: statusColor(meta.status) }}>
            {`${meta.status} ${meta.reason}`.trim()}
          </strong>
          <span>{facts.join(" · ")}</span>
        </p>
        <Button
          variant="ghost"
          size="icon"
          aria-label={t("viewer-save")}
          title={t("viewer-save")}
          onClick={save}
        >
          <Icon name="action.export" />
        </Button>
      </CardHeader>
      {saveError && (
        <p role="alert" className="px-3 py-2 text-danger">
          {i18n.error(saveError)}
        </p>
      )}
      <TabsContent value="pretty">
        <Body meta={meta} execId={execId} pretty />
      </TabsContent>
      <TabsContent value="raw">
        <Body meta={meta} execId={execId} pretty={false} />
      </TabsContent>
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
      <TabsContent value="tests" className="flex flex-col gap-1.5 p-3">
        {errors.map((failure, index) => (
          <p key={index} className="text-danger">
            {failure.message}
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
        {logs.map((log, index) => (
          <p key={index} data-zone="console" className="whitespace-pre-wrap text-fg-muted">
            {log.message}
          </p>
        ))}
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
  const { t } = useApp().i18n;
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
            <span>{t(label[name], { ms: formatMs(duration) })}</span>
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
        {t("viewer-timing-total", { ms: formatMs(at(total)) })}
      </li>
    </ul>
  );
}

/** Corps : en entier dans CodeMirror, ou par fenêtres au-delà du seuil. */
function Body({ meta, execId, pretty }: { meta: ResponseMeta; execId?: number; pretty: boolean }) {
  const { t } = useApp().i18n;
  const { settings } = useApp();
  const size = meta.size ?? 0;
  const threshold = (settings.get<number>("response.virtualThresholdMb") ?? 5) * 1024 * 1024;
  if (size === 0) return <p className="p-3 text-fg-muted">{t("request-response-body-empty")}</p>;
  if (execId === undefined) return null;
  return size > threshold ? (
    <LargeBody execId={execId} pretty={pretty} />
  ) : (
    <SmallBody meta={meta} execId={execId} pretty={pretty} />
  );
}

function LargeBody({ execId, pretty }: { execId: number; pretty: boolean }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [info, setInfo] = useState<LinesInfo>();
  const [error, setError] = useState<CoreError>();
  useEffect(() => {
    let live = true;
    transport
      .responseLines(execId, pretty)
      .then((value) => live && setInfo(value))
      .catch((reason: CoreError) => live && setError(reason));
    return () => {
      live = false;
    };
  }, [transport, execId, pretty]);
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
      execId={execId}
      pretty={pretty}
      lines={info.lines ?? 0}
      label={t(pretty ? "viewer-tab-pretty" : "viewer-tab-raw")}
    />
  );
}

function SmallBody({
  meta,
  execId,
  pretty,
}: {
  meta: ResponseMeta;
  execId: number;
  pretty: boolean;
}) {
  const { t } = useApp().i18n;
  const size = meta.size ?? 0;
  const [body, setBody] = useState<{ text: string; loaded: number }>();
  const [error, setError] = useState<string>();
  useEffect(() => {
    const controller = new AbortController();
    fetch(bodyUrl(execId, 0, Math.min(size, MAX_PREVIEW)), { signal: controller.signal })
      .then(async (response) => {
        if (!response.ok) throw new Error(String(response.status));
        const buffer = await response.arrayBuffer();
        setBody({ text: new TextDecoder().decode(buffer), loaded: buffer.byteLength });
      })
      .catch((reason: unknown) => {
        if (!controller.signal.aborted) {
          setError(reason instanceof Error ? reason.message : String(reason));
        }
      });
    return () => controller.abort();
  }, [execId, size]);
  const text = useMemo(() => {
    if (!body || !pretty) return body?.text ?? "";
    try {
      return JSON.stringify(JSON.parse(body.text), null, 2);
    } catch {
      return body.text;
    }
  }, [body, pretty]);

  if (error) {
    return (
      <p role="alert" className="p-3 text-danger">
        {t("request-response-body-error", { message: error })}
      </p>
    );
  }
  if (!body) return <p className="p-3 text-fg-muted">{t("request-response-loading-body")}</p>;
  return (
    <div className="flex h-full flex-col">
      {body.loaded < size && (
        <p className="px-3 py-1.5 text-warning">
          {t("request-response-truncated", {
            shown: formatSize(body.loaded),
            total: formatSize(size),
          })}
        </p>
      )}
      <div className="min-h-0 flex-1">
        <CodeEditor
          readOnly
          label={t("request-response")}
          language={pretty ? languageOf(contentType(meta)) : undefined}
          value={text}
        />
      </div>
    </div>
  );
}
