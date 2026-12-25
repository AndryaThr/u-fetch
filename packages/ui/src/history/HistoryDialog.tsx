import { useCallback, useEffect, useState } from "react";
import type { ExecEvent, HistoryDetail, HistoryQuery, HistoryRow } from "../bindings";
import { useApp } from "../context";
import { COMMON_METHODS } from "../request/model";
import { formatMs, formatSize, statusColor } from "../request/response";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input, Select } from "../ui/field";
import { Method } from "../ui/method";
import { ConfirmDialog, ErrorText } from "../ui/notice";
import { DataTable } from "../ui/table";
import { Split } from "../ui/split";
import { useTask } from "../ui/useTask";

const PAGE = 50;
const ANY: HistoryQuery = { text: null, status: null, method: null, offset: 0, limit: PAGE };

const output =
  "max-h-72 overflow-auto rounded-md border border-border bg-bg p-3 font-output whitespace-pre-wrap";

/** Historique de la collection : recherche, filtres, détail, rejeu (plan 18). */
export function HistoryDialog({
  collectionId,
  onClose,
}: {
  collectionId: string;
  onClose(): void;
}) {
  const { i18n, transport, language } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const [rows, setRows] = useState<readonly HistoryRow[]>();
  const [text, setText] = useState("");
  const [status, setStatus] = useState("");
  const [method, setMethod] = useState("");
  const [detail, setDetail] = useState<HistoryDetail>();
  const [name, setName] = useState("");
  const [notice, setNotice] = useState("");
  const [clearing, setClearing] = useState(false);

  // Recherche dont `rows` est la réponse : la suite se demande avec elle.
  const [asked, setAsked] = useState(ANY);
  const [complete, setComplete] = useState(true);
  const load = useCallback(
    (query: HistoryQuery) =>
      transport.historyQuery(collectionId, query).then((found) => {
        setAsked(query);
        setComplete(found.length < PAGE);
        setRows(found);
      }, setError),
    [transport, collectionId, setError],
  );
  const loadMore = (known: readonly HistoryRow[]) =>
    void run(async () => {
      const next = await transport.historyQuery(collectionId, { ...asked, offset: known.length });
      // Un envoi fait entre-temps décale les pages : pas de ligne en double.
      const seen = new Set(known.map((row) => row.id));
      setRows([...known, ...next.filter((row) => !seen.has(row.id))]);
      setComplete(next.length < PAGE);
    });
  useEffect(() => void load(ANY), [load]);
  const search = () =>
    load({
      ...ANY,
      text: text.trim() || null,
      status: status ? Number(status) : null,
      method: method || null,
    });

  const replay = (id: number, mode: "exact" | "currentEnvironment") => {
    setNotice("");
    // L'envoi se termine par un événement, pas par la promesse de la commande.
    void run(
      () =>
        new Promise<void>((resolve, reject) => {
          const onEvent = (event: ExecEvent) => {
            if (event.event === "done") {
              setNotice(
                t("history-replay-done", {
                  status: event.meta.status,
                  duration: formatMs(event.meta.timings.total ?? 0, language),
                }),
              );
              resolve();
              // Le cœur écrit le rejeu dans l'historique juste après l'envoi.
              setTimeout(() => void search(), 200);
            } else if (event.event === "failed") reject(event.error);
            else if (event.event === "cancelled") resolve();
          };
          transport.historyReplay(collectionId, id, mode, onEvent).catch(reject);
        }),
    );
  };
  const id = detail?.row.id;

  return (
    <Dialog
      title={t("history-title")}
      className="top-[6vh] h-[86vh] max-h-[86vh] w-[min(1080px,94vw)]"
      onClose={onClose}
    >
      <form
        className="flex flex-wrap items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          void search();
        }}
      >
        <Input
          type="search"
          className="flex-1"
          aria-label={t("history-search")}
          placeholder={t("history-search")}
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
        <Input
          type="number"
          min={100}
          max={599}
          className="w-28"
          aria-label={t("history-status")}
          placeholder={t("history-status")}
          value={status}
          onChange={(e) => setStatus(e.target.value)}
        />
        <Select
          aria-label={t("history-method")}
          value={method}
          onChange={(e) => setMethod(e.target.value)}
        >
          <option value="">{t("history-any")}</option>
          {COMMON_METHODS.map((value) => (
            <option key={value} value={value}>
              {value}
            </option>
          ))}
        </Select>
        <Button type="submit" variant="primary">
          {t("history-search-action")}
        </Button>
        <Button variant="danger" disabled={!rows?.length} onClick={() => setClearing(true)}>
          {t("history-clear")}
        </Button>
      </form>
      <ErrorText error={error} />
      <p role="status" className="text-fg-muted empty:hidden">
        {notice}
      </p>
      <Split id="history" size={430} sized="end">
        <div className="min-w-0 flex-1 overflow-auto border-t border-border">
          {rows?.length === 0 && <p className="p-3 text-fg-muted">{t("history-empty")}</p>}
          {!!rows?.length && (
            <DataTable
              columns={[
                "history-date",
                "history-method",
                "history-status",
                "mcp-server-origin-column",
                "history-url",
                "history-duration",
                "history-size",
              ]}
            >
              {rows.map((row) => (
                <tr
                  key={row.id}
                  className="h-row border-b border-border whitespace-nowrap aria-selected:bg-bg-selected"
                  aria-selected={id !== undefined && id === row.id}
                >
                  <td className="px-2 text-fg-muted">
                    {row.sentAt ? new Date(row.sentAt).toLocaleString(language) : "—"}
                  </td>
                  <td className="px-2">
                    <Method method={row.method} />
                  </td>
                  <td className="px-2" style={{ color: statusColor(row.status ?? 0) }}>
                    {row.status ?? "—"}
                  </td>
                  <td className="px-2 text-fg-muted">
                    {row.origin && (
                      <span
                        title={t("mcp-server-origin-title", {
                          client: row.origin.replace(/^mcp:/, ""),
                        })}
                      >
                        {t("mcp-server-origin")}
                      </span>
                    )}
                  </td>
                  <td className="w-full max-w-0 px-2">
                    <button
                      type="button"
                      className="block w-full cursor-pointer truncate text-left hover:text-accent"
                      title={row.url}
                      aria-label={t("history-row-open", { url: row.url })}
                      onClick={() =>
                        void run(async () => {
                          if (row.id === null) return;
                          setNotice("");
                          setDetail(
                            (await transport.historyGet(collectionId, row.id)) ?? undefined,
                          );
                        })
                      }
                    >
                      {row.url}
                    </button>
                  </td>
                  <td className="px-2 text-right">{formatMs(row.durationMs ?? 0, language)}</td>
                  <td className="px-2 text-right">{formatSize(row.size ?? 0, language)}</td>
                </tr>
              ))}
            </DataTable>
          )}
          {!complete && rows && (
            <Button className="m-2" disabled={busy} onClick={() => loadMore(rows)}>
              {t("git-more")}
            </Button>
          )}
        </div>
        {detail && (
          <section
            aria-label={t("history-detail")}
            className="flex min-w-0 flex-1 flex-col gap-3 overflow-auto border-t border-border p-3"
          >
            <p className="flex items-center gap-2 break-all">
              <Method method={detail.row.method} />
              {detail.row.url}
            </p>
            {typeof id === "number" && (
              <>
                <div className="flex flex-wrap gap-2">
                  <Button disabled={busy} onClick={() => replay(id, "exact")}>
                    {t("history-replay-exact")}
                  </Button>
                  <Button
                    disabled={busy || !detail.row.itemId}
                    onClick={() => replay(id, "currentEnvironment")}
                  >
                    {t("history-replay-current")}
                  </Button>
                </div>
                <form
                  className="flex gap-2"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void run(async () => {
                      const path = await transport.historySave(collectionId, id, null, name.trim());
                      setNotice(t("history-save-done", { path }));
                      setName("");
                    });
                  }}
                >
                  <Input
                    className="flex-1"
                    aria-label={t("history-save-name")}
                    placeholder={t("history-save-name")}
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                  />
                  <Button type="submit" disabled={busy || !name.trim()}>
                    {t("history-save")}
                  </Button>
                </form>
              </>
            )}
            <h3 className="font-semibold">{t("history-request")}</h3>
            <pre tabIndex={0} data-zone="output" className={output}>
              {JSON.stringify(detail.request, null, 2)}
            </pre>
            <h3 className="font-semibold">{t("history-response")}</h3>
            {typeof detail.responseBody === "string" ? (
              <pre tabIndex={0} data-zone="output" className={output}>
                {detail.responseBody}
              </pre>
            ) : (
              <p className="text-fg-muted">{t("history-body-not-saved")}</p>
            )}
          </section>
        )}
      </Split>
      <DialogActions>
        <Button onClick={onClose}>{t("diagnostics-close")}</Button>
      </DialogActions>
      {clearing && (
        <ConfirmDialog
          title={t("history-clear")}
          confirm={t("history-clear")}
          onClose={() => setClearing(false)}
          onConfirm={() =>
            void run(async () => {
              const count = await transport.historyClear(collectionId);
              setRows([]);
              setDetail(undefined);
              setNotice(t("history-clear-done", { count: count ?? 0 }));
            })
          }
        >
          {t("history-clear-confirm")}
        </ConfirmDialog>
      )}
    </Dialog>
  );
}
