import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useRef, useState } from "react";
import type {
  Capture,
  CaptureBody,
  CaptureDetail,
  CaptureHeader,
  CaptureMessage,
  CapturePage,
  CaptureQuery,
  CaptureStatus,
  ImportSummary,
} from "../bindings";
import { ImportDialog } from "../collections/ImportDialog";
import { useApp } from "../context";
import { Icon } from "../icons";
import { CodeEditor } from "../request/CodeEditor";
import { formatMs, formatSize } from "../request/response";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input } from "../ui/field";
import { Method } from "../ui/method";
import { ConfirmDialog, ErrorText } from "../ui/notice";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import { Split } from "../ui/split";
import { useTask } from "../ui/useTask";

/** Intervalle de lecture du journal, dialogue ouvert. */
const REFRESH_MS = 1000;
const ROW = 30;
/** Messages affichés dans le détail (le reste est compté). */
const MAX_MESSAGES = 200;
const FILTERS = ["url", "method", "status", "content"] as const;
const NO_CAPTURES: readonly Capture[] = [];

/**
 * Proxy de capture (plan 61) : démarrage, autorité HTTPS, échanges en direct, et
 * import de ceux qu'on choisit. Le proxy appartient à l'application : fermer ce
 * dialogue ne l'arrête pas.
 */
export default function CaptureDialog({
  collectionId,
  onClose,
}: {
  collectionId: string;
  onClose(): void;
}) {
  const { i18n, transport, collections } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const [status, setStatus] = useState<CaptureStatus>();
  const [query, setQuery] = useState<CaptureQuery>({});
  const [page, setPage] = useState<CapturePage>();
  const [selected, setSelected] = useState<ReadonlySet<number>>(new Set());
  const [open, setOpen] = useState<number>();
  const [confirming, setConfirming] = useState(false);
  const [importing, setImporting] = useState<ImportSummary>();
  const [done, setDone] = useState<string>();

  const act = (action: () => Promise<CaptureStatus>) =>
    void run(async () => setStatus(await action()));
  useEffect(() => {
    let live = true;
    transport.captureStatus().then(
      (read) => live && setStatus((known) => known ?? read),
      (reason) => live && setError(reason),
    );
    return () => {
      live = false;
    };
  }, [transport, setError]);
  // Le cœur ne renvoie le journal que s'il a changé depuis la révision connue.
  useEffect(() => {
    let live = true;
    let timer: number | undefined;
    let known: number | null = null;
    const refresh = async () => {
      try {
        const next = await transport.captureList(query, known);
        if (!live) return;
        if (next) {
          known = next.revision;
          setPage(next);
        }
        timer = window.setTimeout(() => void refresh(), REFRESH_MS);
      } catch (reason) {
        if (live) setError(reason as Parameters<typeof setError>[0]);
      }
    };
    void refresh();
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [transport, query, setError]);

  const captures = page?.captures ?? NO_CAPTURES;
  // Seuls les échanges affichés comptent : un filtre ne cache pas une sélection.
  const chosen = captures.filter((capture) => selected.has(capture.id)).map(({ id }) => id);
  const shown = captures.find((capture) => capture.id === open);
  const allChosen = captures.length > 0 && chosen.length === captures.length;
  function toggle(id: number) {
    const next = new Set(selected);
    if (!next.delete(id)) next.add(id);
    setSelected(next);
  }

  if (importing) {
    return (
      <ImportDialog
        collectionId={collectionId}
        initial={importing}
        onClose={() => setImporting(undefined)}
        onDone={({ collections: added }) => {
          const names = added.map((one) => one.collection.name).join(", ");
          setDone(names || (collections.byId(collectionId)?.name ?? collectionId));
          setImporting(undefined);
          void run(collections.refresh);
        }}
      />
    );
  }
  return (
    <Dialog
      title={t("capture-title")}
      className="top-[5vh] h-[90vh] max-h-[90vh] w-[min(1100px,96vw)]"
      onClose={onClose}
    >
      {status?.url ? (
        <p role="status">
          {t("capture-running")}{" "}
          <code className="font-editor font-semibold select-text">{status.url}</code>{" "}
          <span className="text-fg-muted">{t("capture-configure")}</span>
        </p>
      ) : (
        <p className="text-fg-muted">{t("capture-intro")}</p>
      )}
      <section
        aria-label={t("capture-ca")}
        className="flex flex-wrap items-center gap-2 rounded-md border border-border p-2"
      >
        <p
          className={cn("min-w-60 flex-1", status?.caInstalled ? "text-warning" : "text-fg-muted")}
        >
          {t(status?.caInstalled ? "capture-ca-installed" : "capture-ca-why")}
        </p>
        <Button disabled={busy} onClick={() => void run(transport.captureCaSave)}>
          {t("capture-ca-save")}
        </Button>
        {status?.caInstalled ? (
          <Button disabled={busy} onClick={() => act(transport.captureCaUninstall)}>
            {t("capture-ca-uninstall")}
          </Button>
        ) : (
          <Button disabled={busy || !status} onClick={() => setConfirming(true)}>
            {t("capture-ca-install")}
          </Button>
        )}
      </section>
      <ErrorText error={error} />
      {done && (
        <p role="status" className="text-success">
          {t("import-done", { name: done })}
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        {FILTERS.map((name) => (
          <Input
            key={name}
            type="search"
            className={name === "url" ? "min-w-40 flex-1" : "w-44"}
            aria-label={t(`capture-filter-${name}`)}
            placeholder={t(`capture-filter-${name}`)}
            value={query[name] ?? ""}
            onChange={(event) => setQuery({ ...query, [name]: event.target.value })}
          />
        ))}
        <Button
          variant="ghost"
          disabled={captures.length === 0}
          onClick={() => setSelected(new Set(allChosen ? [] : captures.map(({ id }) => id)))}
        >
          {t(allChosen ? "capture-select-none" : "capture-select-all")}
        </Button>
        <Button
          variant="ghost"
          disabled={busy || !page?.total}
          onClick={() =>
            void run(async () => {
              await transport.captureClear();
              setSelected(new Set());
              setOpen(undefined);
              setPage(undefined);
              // Relit tout de suite, sans attendre le prochain intervalle.
              setQuery({ ...query });
            })
          }
        >
          {t("capture-clear")}
        </Button>
      </div>
      <Split id="capture" size={256} sized="end" orientation="vertical">
        <div className="flex min-w-0 flex-1 flex-col gap-2">
          <Captures
            captures={captures}
            selected={selected}
            open={open}
            onToggle={toggle}
            onOpen={setOpen}
          />
          <p className="text-fg-muted">
            {t("capture-count", {
              shown: captures.length,
              total: page?.total ?? 0,
              selected: chosen.length,
            })}
          </p>
        </div>
        {shown && (
          <Detail
            key={shown.id}
            // Relu quand l'échange avance.
            version={`${shown.state} ${shown.requestSize} ${shown.responseSize}`}
            capture={shown}
            onClose={() => setOpen(undefined)}
          />
        )}
      </Split>
      {chosen.length > 0 && <p className="text-fg-muted">{t("capture-export-note")}</p>}
      <DialogActions>
        <Button onClick={onClose}>{t("capture-close")}</Button>
        <Button
          disabled={busy || chosen.length === 0}
          onClick={() => void run(() => transport.captureExport(chosen))}
        >
          {t("capture-export")}
        </Button>
        <Button
          disabled={busy || chosen.length === 0}
          onClick={() =>
            void run(async () => {
              setDone(undefined);
              setImporting(await transport.captureImport(chosen));
            })
          }
        >
          <Icon name="action.import" />
          {t("capture-import")}
        </Button>
        <Button
          variant={status?.url ? "outline" : "primary"}
          disabled={busy || !status}
          onClick={() => act(status?.url ? transport.captureStop : transport.captureStart)}
        >
          <Icon name={status?.url ? "action.stop" : "action.run"} />
          {t(status?.url ? "capture-stop" : "capture-start")}
        </Button>
      </DialogActions>
      {confirming && (
        <ConfirmDialog
          title={t("capture-ca")}
          confirm={t("capture-ca-install")}
          onConfirm={() => act(transport.captureCaInstall)}
          onClose={() => setConfirming(false)}
        >
          {t("capture-ca-confirm")}
        </ConfirmDialog>
      )}
    </Dialog>
  );
}

/** Échanges, du plus récent au plus ancien ; seules les lignes visibles sont dans le DOM. */
function Captures({
  captures,
  selected,
  open,
  onToggle,
  onOpen,
}: {
  captures: readonly Capture[];
  selected: ReadonlySet<number>;
  open?: number;
  onToggle(id: number): void;
  onOpen(id: number): void;
}) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  const container = useRef<HTMLDivElement>(null);
  // oxlint-disable-next-line react/incompatible-library -- React Compiler n'est pas utilisé.
  const virtualizer = useVirtualizer({
    count: captures.length,
    getScrollElement: () => container.current,
    getItemKey: (index) => captures[index]?.id ?? index,
    estimateSize: () => ROW,
    overscan: 10,
  });
  const status = (capture: Capture) => {
    if (capture.state === "failed") return t("capture-failed");
    return capture.status ?? t("capture-open");
  };
  if (captures.length === 0) return <p className="flex-1 text-fg-muted">{t("capture-empty")}</p>;
  return (
    <div
      ref={container}
      role="list"
      aria-label={t("capture-list")}
      className="min-h-24 flex-1 overflow-auto rounded-md border border-border"
    >
      <div role="presentation" className="relative" style={{ height: virtualizer.getTotalSize() }}>
        {virtualizer.getVirtualItems().map(({ index, key, start }) => {
          const capture = captures[index];
          if (!capture) return null;
          return (
            <div
              key={key}
              role="listitem"
              aria-posinset={index + 1}
              aria-setsize={captures.length}
              className={cn(
                "absolute inset-x-0 top-0 flex items-center gap-2 px-2 hover:bg-bg-hover",
                capture.id === open && "bg-bg-selected hover:bg-bg-selected",
              )}
              style={{ height: ROW, transform: `translateY(${start}px)` }}
            >
              <input
                type="checkbox"
                aria-label={t("capture-select", { url: capture.url })}
                checked={selected.has(capture.id)}
                onChange={() => onToggle(capture.id)}
              />
              <button
                type="button"
                aria-pressed={capture.id === open}
                title={capture.error ?? capture.url}
                className="flex min-w-0 flex-1 cursor-pointer items-center gap-3 text-left"
                onClick={() => onOpen(capture.id)}
              >
                <Method method={capture.method} />
                <span
                  className={cn(
                    "w-16 shrink-0 truncate",
                    (capture.state === "failed" || (capture.status ?? 0) >= 400) && "text-danger",
                  )}
                >
                  {status(capture)}
                </span>
                <span className="w-20 shrink-0 truncate text-fg-muted">{capture.kind}</span>
                <span className="min-w-0 flex-1 truncate font-editor">{capture.url}</span>
                <span className="w-16 shrink-0 text-right text-fg-muted">
                  {formatSize(capture.responseSize ?? 0, language)}
                </span>
                <span className="w-20 shrink-0 text-right text-fg-muted">
                  {formatMs(capture.durationMs ?? 0, language)}
                </span>
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}

function Detail({
  capture,
  version,
  onClose,
}: {
  capture: Capture;
  version: string;
  onClose(): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { error, setError } = useTask();
  const [detail, setDetail] = useState<CaptureDetail>();
  useEffect(() => {
    let live = true;
    transport.captureDetail(capture.id).then(
      (read) => live && setDetail(read),
      (reason) => live && setError(reason),
    );
    return () => {
      live = false;
    };
  }, [transport, capture.id, version, setError]);
  const messages = detail?.messages ?? [];
  return (
    <section aria-label={t("capture-detail")} className="flex min-w-0 flex-1 flex-col pt-2">
      <ErrorText error={error} />
      {capture.error && <p className="text-danger select-text">{capture.error}</p>}
      <Tabs defaultValue="response">
        <div className="flex items-center border-b border-border">
          <TabsList aria-label={t("capture-detail")} className="flex-1">
            <TabsTrigger value="response">{t("capture-response")}</TabsTrigger>
            <TabsTrigger value="request">{t("capture-request")}</TabsTrigger>
            {messages.length > 0 && (
              <TabsTrigger value="messages">{t("capture-messages")}</TabsTrigger>
            )}
          </TabsList>
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("capture-detail-close")}
            title={t("capture-detail-close")}
            onClick={onClose}
          >
            <Icon name="action.close" />
          </Button>
        </div>
        <TabsContent value="response">
          <Side
            label={t("capture-response")}
            headers={detail?.responseHeaders ?? []}
            body={detail?.responseBody}
          />
        </TabsContent>
        <TabsContent value="request">
          <Side
            label={t("capture-request")}
            headers={detail?.requestHeaders ?? []}
            body={detail?.requestBody}
          />
        </TabsContent>
        <TabsContent value="messages">
          <Messages messages={messages} />
        </TabsContent>
      </Tabs>
    </section>
  );
}

/** JSON indenté, ou le texte tel quel ; jamais interprété comme du HTML. */
function pretty(text: string): { text: string; json: boolean } {
  try {
    const value: unknown = JSON.parse(text);
    if (typeof value === "object") return { text: JSON.stringify(value, null, 2), json: true };
  } catch {
    // Pas du JSON : montré tel quel.
  }
  return { text, json: false };
}

function Side({
  label,
  headers,
  body,
}: {
  label: string;
  headers: readonly CaptureHeader[];
  body?: CaptureBody | null;
}) {
  const { t } = useApp().i18n;
  const content = pretty(body?.content ?? "");
  return (
    <div className="grid h-full grid-cols-[repeat(auto-fit,minmax(min(280px,100%),1fr))] gap-2 pt-1">
      <dl tabIndex={0} className="min-h-0 overflow-auto font-editor select-text">
        {headers.map(({ name, value }, index) => (
          <div key={index} className="flex gap-2">
            <dt className="shrink-0 text-fg-muted">{name}</dt>
            <dd className="break-all">{value}</dd>
          </div>
        ))}
      </dl>
      <div className="flex min-h-0 flex-col">
        {body?.binary && <p className="text-fg-muted">{t("capture-binary")}</p>}
        {body?.truncated && <p className="text-warning">{t("capture-truncated")}</p>}
        {body ? (
          <div className="min-h-0 flex-1">
            <CodeEditor
              key={content.json ? "json" : "text"}
              readOnly
              label={label}
              language={content.json ? "json" : undefined}
              value={content.text}
            />
          </div>
        ) : (
          <p className="text-fg-muted">{t("capture-no-body")}</p>
        )}
      </div>
    </div>
  );
}

function Messages({ messages }: { messages: readonly CaptureMessage[] }) {
  const { t } = useApp().i18n;
  return (
    <>
      <ol className="font-editor select-text">
        {messages.slice(0, MAX_MESSAGES).map((message, index) => (
          <li key={index} className="flex gap-3 border-b border-border py-0.5">
            <span className="w-20 shrink-0 text-fg-muted">
              {message.name ?? t(message.sent ? "capture-sent" : "capture-received")}
            </span>
            <span className="break-all whitespace-pre-wrap">{message.content}</span>
          </li>
        ))}
      </ol>
      {messages.length > MAX_MESSAGES && (
        <p className="text-fg-muted">
          {t("capture-messages-more", { count: messages.length - MAX_MESSAGES })}
        </p>
      )}
    </>
  );
}
