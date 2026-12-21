import { createEffect, createMemo, createSignal, For, onCleanup, Show } from "solid-js";
import type { CoreError, JsonValue, LinesInfo, ScriptReport, TablePage } from "../bindings";
import { useApp } from "../context";
import {
  JSONPATH_PLACEHOLDER,
  formatMs,
  formatSize,
  bodyUrl,
  hexDump,
  statusColor,
  type ResponseViewState,
} from "./response";
import { VirtualViewer } from "./VirtualViewer";
import { ScriptConsole, ScriptTests } from "./ScriptReports";
import { JsonTree, type AssertionChoice } from "./JsonTree";

const MAX_PREVIEW = 1_000_000;

type ResponseTab =
  "pretty" | "raw" | "hex" | "preview" | "headers" | "cookies" | "timings" | "tests" | "console";

interface BodyView {
  loading: boolean;
  text?: string;
  error?: string;
  loaded?: number;
  total?: number;
}

/** Visualiseur de réponse : Pretty/Raw/Hex/Preview, JSONPath, tableau, en-têtes, cookies, temps. */
export function ResponsePane(props: {
  state: ResponseViewState;
  execId?: number;
  reports?: readonly ScriptReport[];
  /** Génère et ajoute une assertion depuis le menu contextuel d'une valeur JSON. */
  onAssertion?: (kind: AssertionChoice, path: string, value: JsonValue) => void;
  /** Fige la réponse courante en snapshot (`<requête>.snapshots/<nom>.yaml`). */
  onSnapshot?: (name: string, ignore: string[]) => Promise<string>;
}) {
  const { i18n, transport, settings } = useApp();
  const { t, error } = i18n;
  const [view, setView] = createSignal<ResponseTab>("pretty");
  const [body, setBody] = createSignal<BodyView>({ loading: false });
  const [jsonPath, setJsonPath] = createSignal("$");
  const [filtered, setFiltered] = createSignal<string>();
  const [table, setTable] = createSignal<TablePage>();
  const [actionError, setActionError] = createSignal<CoreError>();
  const [busy, setBusy] = createSignal(false);
  const [lines, setLines] = createSignal<LinesInfo & { pretty: boolean; execId: number }>();
  const [saved, setSaved] = createSignal(false);
  const [snapshotOpen, setSnapshotOpen] = createSignal(false);
  const [snapshotName, setSnapshotName] = createSignal("reference");
  const [snapshotIgnore, setSnapshotIgnore] = createSignal("");
  const [snapshotPath, setSnapshotPath] = createSignal<string>();
  const [snapshotBusy, setSnapshotBusy] = createSignal(false);
  /** Au-delà de ce seuil (paramètre `response.virtualThresholdMb`), visualiseur virtuel. */
  const threshold = () => (settings.get<number>("response.virtualThresholdMb") ?? 5) * 1024 * 1024;
  const large = () => (props.state.meta?.size ?? 0) > threshold();
  const lineMode = () => (view() === "pretty" ? true : view() === "raw" ? false : undefined);
  createEffect(() => {
    const id = props.execId;
    const pretty = lineMode();
    if (props.state.phase !== "done" || id === undefined || !large() || pretty === undefined) {
      return;
    }
    const current = lines();
    if (current && current.execId === id && current.pretty === pretty) return;
    setLines(undefined);
    transport
      .responseLines(id, pretty)
      .then((info) => setLines({ ...info, pretty, execId: id }))
      .catch((reason: CoreError) => setActionError(reason));
  });
  const virtual = () => {
    const info = lines();
    return large() && info && info.execId === props.execId && info.pretty === lineMode()
      ? info
      : undefined;
  };
  const saveBody = () =>
    runAction(async () => {
      const id = props.execId;
      if (id === undefined) return;
      const type =
        props.state.meta?.headers.find((h) => h.name.toLowerCase() === "content-type")?.value ?? "";
      const extension = type.includes("json")
        ? "json"
        : type.includes("xml")
          ? "xml"
          : type.includes("html")
            ? "html"
            : type.startsWith("text/")
              ? "txt"
              : "bin";
      setSaved(await transport.responseSave(id, `response.${extension}`));
    });

  createEffect(() => {
    const state = props.state;
    const id = props.execId;
    if (state.phase !== "done" || !state.meta || id === undefined) {
      setBody({ loading: false });
      setFiltered(undefined);
      setTable(undefined);
      return;
    }
    const total = state.meta.size ?? 0;
    if (total === 0) {
      setBody({ loading: false, text: "", loaded: 0, total: 0 });
      return;
    }
    const controller = new AbortController();
    setBody({ loading: true, total });
    const wanted = Math.min(total, MAX_PREVIEW);
    fetch(bodyUrl(id, 0, wanted), { signal: controller.signal })
      .then(async (response) => {
        if (!response.ok) throw new Error(String(response.status));
        const buffer = await response.arrayBuffer();
        const text = new TextDecoder("utf-8", { fatal: false }).decode(buffer);
        setBody({ loading: false, text, loaded: buffer.byteLength, total });
      })
      .catch((reason: unknown) => {
        if (controller.signal.aborted) return;
        setBody({
          loading: false,
          error: reason instanceof Error ? reason.message : String(reason),
          total,
        });
      });
    onCleanup(() => controller.abort());
  });

  const bodyText = () => body().text ?? "";
  const prettyText = createMemo(() => {
    const text = bodyText();
    if (text === "" || large()) return text;
    try {
      return JSON.stringify(JSON.parse(text), null, 2);
    } catch {
      return text;
    }
  });
  const isJson = () => {
    try {
      JSON.parse(bodyText());
      return true;
    } catch {
      return false;
    }
  };
  const isHtml = () => bodyText().trimStart().toLowerCase().startsWith("<!doctype html");
  const hexText = createMemo(() => hexDump(bodyText()));
  const cookies = () => {
    const received = props.state.meta?.setCookies ?? [];
    const headers = received.length
      ? received
      : (props.state.meta?.headers ?? []).filter(
          (header) => header.name.toLowerCase() === "set-cookie",
        );
    return headers.map((header) => header.value.split(";")[0] ?? header.value);
  };
  const timingRows = () => {
    const timing = props.state.meta?.timings;
    if (!timing) return [];
    return [
      [t("request-response-stage-dns", { ms: formatMs(timing.namelookup ?? 0) })],
      [t("request-response-stage-connect", { ms: formatMs(timing.connect ?? 0) })],
      [t("request-response-stage-tls", { ms: formatMs(timing.appconnect ?? 0) })],
      [
        t("request-response-stage-headers", {
          status: props.state.meta?.status ?? 0,
          version: props.state.meta?.version ?? "",
        }),
      ],
      [t("viewer-timing-starttransfer", { ms: formatMs(timing.starttransfer ?? 0) })],
      [t("viewer-timing-total", { ms: formatMs(timing.total ?? 0) })],
    ];
  };
  const stageLines = (): string[] => {
    const stages = props.state.stages;
    const out: string[] = [];
    if (stages.dns !== undefined)
      out.push(t("request-response-stage-dns", { ms: formatMs(stages.dns) }));
    if (stages.connected !== undefined)
      out.push(t("request-response-stage-connect", { ms: formatMs(stages.connected) }));
    if (stages.tls !== undefined)
      out.push(t("request-response-stage-tls", { ms: formatMs(stages.tls) }));
    if (stages.status !== undefined)
      out.push(
        t("request-response-stage-headers", {
          status: stages.status,
          version: stages.version ?? "",
        }),
      );
    return out;
  };

  const runAction = async (action: () => Promise<void>) => {
    setActionError(undefined);
    setBusy(true);
    try {
      await action();
    } catch (reason) {
      setActionError(reason as CoreError);
    } finally {
      setBusy(false);
    }
  };
  const runJsonPath = () =>
    runAction(async () => {
      const id = props.execId;
      if (id === undefined) return;
      const values = await transport.responseJsonpath(id, jsonPath().trim() || "$");
      setFiltered(JSON.stringify(values, null, 2));
      setTable(undefined);
    });
  const runTable = (offset = 0) =>
    runAction(async () => {
      const id = props.execId;
      if (id === undefined) return;
      const path = jsonPath().trim();
      const page = await transport.responseTable(id, path === "$" ? null : path, offset, 100);
      setTable(page);
      setFiltered(undefined);
    });
  const saveSnapshot = () =>
    runAction(async () => {
      if (!props.onSnapshot) return;
      setSnapshotPath(undefined);
      setSnapshotBusy(true);
      try {
        const ignore = snapshotIgnore()
          .split(/[\n,]/)
          .map((item) => item.trim())
          .filter((item) => item !== "");
        setSnapshotPath(await props.onSnapshot(snapshotName().trim(), ignore));
      } finally {
        setSnapshotBusy(false);
      }
    });

  const tabs: readonly ResponseTab[] = [
    "pretty",
    "raw",
    "hex",
    "preview",
    "headers",
    "cookies",
    "timings",
    "tests",
    "console",
  ];
  const label = (tab: ResponseTab) => t(`viewer-tab-${tab}`);

  return (
    <section class="uf-response" aria-label={t("request-response")} data-zone="ui">
      <header class="uf-response-head">
        <h2>{t("request-response")}</h2>
      </header>
      <Show when={(props.reports ?? []).some((report) => report.blocked)}>
        <p class="uf-warning" role="alert">
          {t("scripts-blocked")}
        </p>
      </Show>
      <Show when={props.state.phase === "idle"}>
        <p class="uf-muted">{t("request-response-empty")}</p>
      </Show>
      <Show when={props.state.phase === "sending"}>
        <div class="uf-response-pending" role="status">
          <p>{t("request-response-sending")}</p>
          <Show when={stageLines().length > 0}>
            <ul class="uf-response-stages">
              <For each={stageLines()}>{(line) => <li>{line}</li>}</For>
            </ul>
          </Show>
          <Show when={props.state.progress}>
            {(progress) => (
              <p class="uf-muted">
                {t("request-response-progress", {
                  down: formatSize(progress().down),
                  up: formatSize(progress().up),
                })}
              </p>
            )}
          </Show>
        </div>
      </Show>
      <Show when={props.state.phase === "cancelled"}>
        <p class="uf-muted" role="status">
          {t("request-response-cancelled")}
        </p>
      </Show>
      <Show when={props.state.phase === "failed" && props.state.error}>
        {(err) => (
          <p class="uf-error" role="alert">
            {error(err())}
          </p>
        )}
      </Show>
      <Show when={props.state.phase === "done" && props.state.meta}>
        {(meta) => (
          <>
            <p class="uf-response-summary">
              <strong class="uf-response-status" style={{ color: statusColor(meta().status) }}>
                {meta().status}
              </strong>
              <span>{meta().reason}</span>
              <span class="uf-muted">{meta().version}</span>
              <span class="uf-muted">{formatMs(meta().timings.total ?? 0)}</span>
              <span class="uf-muted">{formatSize(meta().size ?? 0)}</span>
              <Show when={meta().compressedSize}>
                {(compressed) => (
                  <span class="uf-muted">
                    {t("viewer-compressed", { size: formatSize(compressed()) })}
                  </span>
                )}
              </Show>
              <Show when={meta().remoteIp}>{(ip) => <span class="uf-muted">{ip()}</span>}</Show>
              <Show when={meta().redirects > 0}>
                <span class="uf-muted">
                  {t("request-response-redirects", { count: meta().redirects })}
                </span>
              </Show>
            </p>
            <div class="uf-response-tabs" role="tablist" aria-label={t("request-response")}>
              <For each={tabs}>
                {(tab) => (
                  <button
                    type="button"
                    role="tab"
                    aria-selected={view() === tab}
                    onClick={() => setView(tab)}
                  >
                    {label(tab)}
                  </button>
                )}
              </For>
            </div>
            <Show
              when={
                view() !== "headers" &&
                view() !== "cookies" &&
                view() !== "timings" &&
                view() !== "tests" &&
                view() !== "console"
              }
            >
              <div class="uf-viewer-tools">
                <label>
                  <span>{t("viewer-jsonpath")}</span>
                  <input
                    type="text"
                    value={jsonPath()}
                    spellcheck={false}
                    placeholder={JSONPATH_PLACEHOLDER}
                    onInput={(e) => setJsonPath(e.currentTarget.value)}
                  />
                </label>
                <button type="button" disabled={busy()} onClick={runJsonPath}>
                  {t("viewer-filter")}
                </button>
                <button type="button" disabled={busy()} onClick={() => runTable(0)}>
                  {t("viewer-table")}
                </button>
                <button type="button" disabled={busy()} onClick={saveBody}>
                  {t("viewer-save")}
                </button>
                <Show when={props.onSnapshot && props.execId !== undefined}>
                  <button type="button" onClick={() => setSnapshotOpen((open) => !open)}>
                    {t("snapshot-open")}
                  </button>
                </Show>
                <Show when={saved()}>
                  <span class="uf-muted" role="status">
                    {t("viewer-saved")}
                  </span>
                </Show>
              </div>
            </Show>
            <Show when={snapshotOpen()}>
              <div class="uf-snapshot-panel">
                <label>
                  <span>{t("snapshot-name")}</span>
                  <input
                    type="text"
                    value={snapshotName()}
                    onInput={(event) => setSnapshotName(event.currentTarget.value)}
                  />
                </label>
                <label>
                  <span>{t("snapshot-ignore")}</span>
                  <input
                    type="text"
                    value={snapshotIgnore()}
                    placeholder={t("snapshot-ignore-placeholder")}
                    onInput={(event) => setSnapshotIgnore(event.currentTarget.value)}
                  />
                </label>
                <button
                  type="button"
                  class="uf-primary"
                  disabled={snapshotBusy() || snapshotName().trim() === ""}
                  onClick={saveSnapshot}
                >
                  {t("snapshot-save")}
                </button>
                <Show when={snapshotPath()}>
                  {(savedPath) => (
                    <p class="uf-muted" role="status">
                      {t("snapshot-saved", { path: savedPath() })}
                    </p>
                  )}
                </Show>
              </div>
            </Show>
            <Show when={actionError()}>
              {(err) => (
                <p class="uf-error" role="alert">
                  {error(err())}
                </p>
              )}
            </Show>
            <Show when={filtered() !== undefined}>
              <pre class="uf-response-body" data-zone="output" tabIndex={0}>
                <code>{filtered()}</code>
              </pre>
            </Show>
            <Show when={table()}>
              {(page) => (
                <>
                  <table class="uf-viewer-table">
                    <thead>
                      <tr>
                        <For each={page().columns}>{(column) => <th scope="col">{column}</th>}</For>
                      </tr>
                    </thead>
                    <tbody>
                      <For each={page().rows}>
                        {(row) => (
                          <tr>
                            <For each={row}>
                              {(cell) => (
                                <td>
                                  {typeof cell === "object" ? JSON.stringify(cell) : String(cell)}
                                </td>
                              )}
                            </For>
                          </tr>
                        )}
                      </For>
                    </tbody>
                  </table>
                  <Show when={page().rows.length === 0}>
                    <p class="uf-muted">{t("viewer-table-empty")}</p>
                  </Show>
                  <p class="uf-muted">
                    {t("viewer-table-count", {
                      shown: page().rows.length,
                      total: page().total ?? 0,
                    })}
                  </p>
                  <Show when={(page().offset ?? 0) + page().rows.length < (page().total ?? 0)}>
                    <button
                      type="button"
                      onClick={() => runTable((page().offset ?? 0) + page().rows.length)}
                    >
                      {t("viewer-table-next")}
                    </button>
                  </Show>
                </>
              )}
            </Show>
            <Show
              when={
                view() === "pretty" || view() === "raw" || view() === "hex" || view() === "preview"
              }
            >
              <Show when={body().loading}>
                <p class="uf-muted" role="status">
                  {t("request-response-loading-body")}
                </p>
              </Show>
              <Show when={body().error}>
                {(message) => (
                  <p class="uf-error" role="alert">
                    {t("request-response-body-error", { message: message() })}
                  </p>
                )}
              </Show>
              <Show when={virtual()}>
                {(info) => (
                  <VirtualViewer
                    execId={info().execId}
                    pretty={info().pretty}
                    lines={info().lines ?? 0}
                    label={label(view())}
                  />
                )}
              </Show>
              <Show when={large() && lineMode() !== undefined && !virtual()}>
                <p class="uf-muted" role="status">
                  {t("viewer-indexing")}
                </p>
              </Show>
              <Show
                when={
                  !body().loading &&
                  body().text !== undefined &&
                  !(large() && lineMode() !== undefined)
                }
              >
                <Show when={bodyText() !== ""}>
                  <Show when={view() === "pretty"}>
                    <Show
                      when={isJson() && props.onAssertion !== undefined}
                      fallback={
                        <pre class="uf-response-body" data-zone="output" tabIndex={0}>
                          <code>{prettyText()}</code>
                        </pre>
                      }
                    >
                      <div class="uf-response-body uf-json-tree-wrap" data-zone="output">
                        <JsonTree value={JSON.parse(bodyText())} onAssertion={props.onAssertion} />
                      </div>
                    </Show>
                  </Show>
                  <Show when={view() === "raw"}>
                    <pre class="uf-response-body" data-zone="output" tabIndex={0}>
                      <code>{bodyText()}</code>
                    </pre>
                  </Show>
                  <Show when={view() === "hex"}>
                    <pre class="uf-response-body" data-zone="output" tabIndex={0}>
                      <code>{hexText()}</code>
                    </pre>
                  </Show>
                  <Show when={view() === "preview"}>
                    <p class="uf-muted">{t("viewer-preview-hint")}</p>
                    <iframe
                      class="uf-viewer-preview"
                      title={t("viewer-tab-preview")}
                      sandbox=""
                      srcdoc={isHtml() || !isJson() ? bodyText() : prettyText()}
                    />
                  </Show>
                  <Show when={(body().loaded ?? 0) < (body().total ?? 0)}>
                    <p class="uf-warning">
                      {t("request-response-truncated", {
                        shown: formatSize(body().loaded ?? 0),
                        total: formatSize(body().total ?? 0),
                      })}
                    </p>
                  </Show>
                </Show>
                <Show when={bodyText() === ""}>
                  <p class="uf-muted">{t("request-response-body-empty")}</p>
                </Show>
              </Show>
            </Show>
            <Show when={view() === "headers"}>
              <table class="uf-response-headers">
                <tbody aria-label={t("request-tab-headers")}>
                  <For each={meta().headers}>
                    {(header) => (
                      <tr>
                        <th scope="row">{header.name}</th>
                        <td>{header.value}</td>
                      </tr>
                    )}
                  </For>
                </tbody>
              </table>
            </Show>
            <Show when={view() === "cookies"}>
              <Show
                when={cookies().length > 0}
                fallback={<p class="uf-muted">{t("viewer-cookies-empty")}</p>}
              >
                <ul class="uf-viewer-cookies">
                  <For each={cookies()}>
                    {(cookie) => (
                      <li>
                        <code>{cookie}</code>
                      </li>
                    )}
                  </For>
                </ul>
              </Show>
            </Show>
            <Show when={view() === "timings"}>
              <ul class="uf-response-stages">
                <For each={timingRows()}>{(row) => <li>{row[0]}</li>}</For>
              </ul>
            </Show>
            <Show when={view() === "tests"}>
              <ScriptTests reports={props.reports ?? []} />
            </Show>
            <Show when={view() === "console"}>
              <ScriptConsole reports={props.reports ?? []} />
            </Show>
          </>
        )}
      </Show>
    </section>
  );
}
