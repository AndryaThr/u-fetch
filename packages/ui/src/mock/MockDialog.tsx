import { useEffect, useState } from "react";
import type { MockRequest, MockStatus } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Input } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { DataTable } from "../ui/table";
import { useTask } from "../ui/useTask";

const DEFAULT_PORT = "4011";
const RECORD_PLACEHOLDER = "https://api.example.com";
const DEFAULT_HOST = "127.0.0.1";
/** Intervalle de lecture du journal, dialogue ouvert. */
const REFRESH_MS = 1000;
const LOG_ROWS = 100;

const isLocal = (host: string) =>
  host === "" || host === "localhost" || host === "::1" || host.startsWith("127.");

/**
 * Serveur de mock (plan 55) : démarrage, enregistrement d'une API réelle et
 * journal. Le serveur appartient à l'application : fermer ne l'arrête pas.
 */
export default function MockDialog({
  collectionId,
  onClose,
}: {
  collectionId: string;
  onClose(): void;
}) {
  const { i18n, transport, language, collections } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const [status, setStatus] = useState<MockStatus | null>(null);
  const [requests, setRequests] = useState<readonly MockRequest[]>([]);
  const [port, setPort] = useState(DEFAULT_PORT);
  const [host, setHost] = useState(DEFAULT_HOST);
  const [record, setRecord] = useState("");

  // Pas de lecture pendant un démarrage ou un arrêt : elle rendrait un état périmé.
  useEffect(() => {
    if (busy) return;
    let live = true;
    let timer: number | undefined;
    const refresh = async () => {
      try {
        const [info, rows] = await Promise.all([
          transport.mockInfo(),
          transport.mockRequests(LOG_ROWS),
        ]);
        if (!live) return;
        setStatus(info);
        setRequests(info ? rows : []);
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
  }, [transport, busy, setError]);

  const mine = status?.collectionId === collectionId ? status.info : undefined;
  const portNumber = Number(port);
  const validPort = /^\d+$/.test(port.trim()) && portNumber < 65536;
  const times = new Intl.DateTimeFormat(language, { timeStyle: "medium" });
  const durations = new Intl.NumberFormat(language, { maximumFractionDigits: 1 });

  return (
    <Dialog
      title={t("mock-title")}
      className="top-[8vh] max-h-[84vh] w-[min(760px,94vw)]"
      onClose={onClose}
    >
      <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto pr-1">
        <p className="text-fg-muted">{t("mock-intro")}</p>
        {status && !mine && (
          <p className="text-warning">
            {t("mock-other", {
              name: collections.byId(status.collectionId)?.name ?? status.collectionId,
            })}
          </p>
        )}
        {mine ? (
          <div role="status" className="flex flex-col gap-1">
            <p>
              {t("mock-running")}{" "}
              <code className="font-editor font-semibold select-text">{mine.url}</code>
            </p>
            <p className="text-fg-muted">
              {t("mock-counts", {
                routes: mine.routes,
                rules: mine.rules,
                realtime: mine.realtime,
              })}
            </p>
            {mine.record && <p>{t("mock-recording", { url: mine.record })}</p>}
          </div>
        ) : (
          <form
            id="mock-form"
            className="flex flex-col gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              if (!validPort || busy) return;
              void run(async () => {
                setRequests([]);
                setStatus(
                  await transport.mockStart(
                    collectionId,
                    portNumber,
                    host.trim() || null,
                    record.trim() || null,
                  ),
                );
              });
            }}
          >
            <Field label={t("mock-port")}>
              <Input
                type="number"
                min={0}
                max={65535}
                value={port}
                aria-invalid={!validPort}
                onChange={(event) => setPort(event.target.value)}
              />
            </Field>
            <Field label={t("mock-host")}>
              <Input value={host} onChange={(event) => setHost(event.target.value)} />
            </Field>
            {!isLocal(host.trim()) && <p className="text-warning">{t("mock-exposed")}</p>}
            <Field label={t("mock-record")}>
              <Input
                type="url"
                placeholder={RECORD_PLACEHOLDER}
                value={record}
                onChange={(event) => setRecord(event.target.value)}
              />
            </Field>
            {record.trim() && <p className="text-fg-muted">{t("mock-record-hint")}</p>}
          </form>
        )}
        <ErrorText error={error} />
        {mine && (
          <section aria-label={t("mock-journal")} className="border-t border-border pt-3">
            <h3 className="font-semibold">{t("mock-journal")}</h3>
            {requests.length === 0 ? (
              <p className="text-fg-muted">{t("mock-empty")}</p>
            ) : (
              <DataTable
                label={t("mock-journal")}
                columns={[
                  "mock-time",
                  "mock-method",
                  "mock-path",
                  "mock-status",
                  "mock-source",
                  "mock-duration",
                ]}
              >
                {requests.map((row) => (
                  <tr key={row.seq} className="border-b border-border align-top">
                    <td className="px-2 py-1 whitespace-nowrap">{times.format(row.at ?? 0)}</td>
                    <td className="px-2 py-1">{row.method}</td>
                    <td className="px-2 py-1 font-editor break-all select-text">
                      {row.query ? `${row.path}?${row.query}` : row.path}
                    </td>
                    <td className="px-2 py-1">{row.status}</td>
                    <td className="px-2 py-1 break-all">{row.source}</td>
                    <td className="px-2 py-1 whitespace-nowrap">
                      {`${durations.format(row.durationMs ?? 0)} ms`}
                    </td>
                  </tr>
                ))}
              </DataTable>
            )}
          </section>
        )}
      </div>
      <DialogActions>
        <Button onClick={onClose}>{t("mock-close")}</Button>
        {mine ? (
          <Button
            disabled={busy}
            onClick={() =>
              void run(async () => {
                await transport.mockStop();
                setStatus(null);
              })
            }
          >
            <Icon name="action.stop" />
            {t("mock-stop")}
          </Button>
        ) : (
          <Button type="submit" form="mock-form" variant="primary" disabled={busy || !validPort}>
            <Icon name="action.run" />
            {t("mock-start")}
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}
