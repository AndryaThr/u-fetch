import { createSignal, For, onMount, Show } from "solid-js";
import type { CoreError, ExecEvent, HistoryDetail, HistoryQuery, HistoryRow } from "../bindings";
import { useApp } from "../context";
import { formatMs, formatSize } from "../request/response";
import { Dialog } from "../shell/Dialog";

const PAGE = 50;

/** Historique de la collection : recherche FTS5, filtres, aperçu du détail (plan 18). */
export function HistoryDialog(props: { collectionId: string; onClose(): void }) {
  const { i18n, transport } = useApp();
  const { t, error } = i18n;
  const [rows, setRows] = createSignal<HistoryRow[]>([]);
  const [text, setText] = createSignal("");
  const [status, setStatus] = createSignal("");
  const [method, setMethod] = createSignal("");
  const [detail, setDetail] = createSignal<HistoryDetail>();
  const [failure, setFailure] = createSignal<CoreError>();
  const [busy, setBusy] = createSignal(false);
  const [notice, setNotice] = createSignal<string>();

  const load = (offset = 0) => {
    setBusy(true);
    setFailure(undefined);
    const statusValue = status().trim();
    const query: HistoryQuery = {
      text: text().trim() || null,
      status: statusValue === "" ? null : Number(statusValue),
      method: method() || null,
      offset,
      limit: PAGE,
    };
    transport
      .historyQuery(props.collectionId, query)
      .then(setRows)
      .catch((reason: CoreError) => setFailure(reason))
      .finally(() => setBusy(false));
  };
  onMount(() => load());

  const open = (row: HistoryRow) => {
    if (row.id === null || row.id === undefined) return;
    setFailure(undefined);
    transport
      .historyGet(props.collectionId, row.id)
      .then((value) => setDetail(value ?? undefined))
      .catch((reason: CoreError) => setFailure(reason));
  };
  const clear = () => {
    if (!window.confirm(t("history-clear-confirm"))) return;
    setBusy(true);
    transport
      .historyClear(props.collectionId)
      .then((count) => {
        setRows([]);
        setDetail(undefined);
        setNotice(t("history-clear-done", { count: count ?? 0 }));
      })
      .catch((reason: CoreError) => setFailure(reason))
      .finally(() => setBusy(false));
  };
  const replay = (id: number | null, mode: "exact" | "currentEnvironment") => {
    if (id === null) return;
    setBusy(true);
    setFailure(undefined);
    setNotice(undefined);
    const finish = (event: ExecEvent) => {
      if (event.event === "done") {
        setNotice(
          t("history-replay-done", {
            status: event.meta.status,
            duration: formatMs(event.meta.timings.total ?? 0),
          }),
        );
        setBusy(false);
        // Le rejeu est écrit dans l'historique hors du chemin d'envoi : relire un peu après.
        setTimeout(() => load(), 200);
      } else if (event.event === "failed") {
        setFailure(event.error);
        setBusy(false);
      } else if (event.event === "cancelled") {
        setBusy(false);
      }
    };
    transport.historyReplay(props.collectionId, id, mode, finish).catch((reason: CoreError) => {
      setFailure(reason);
      setBusy(false);
    });
  };
  const [saveName, setSaveName] = createSignal("");
  const save = (id: number | null) => {
    if (id === null) return;
    const name = saveName().trim();
    if (!name) return;
    setBusy(true);
    setFailure(undefined);
    transport
      .historySave(props.collectionId, id, null, name)
      .then((path) => setNotice(t("history-save-done", { path })))
      .catch((reason: CoreError) => setFailure(reason))
      .finally(() => setBusy(false));
  };
  const date = (value: number | null | undefined) =>
    value ? new Date(value).toLocaleString() : "—";

  return (
    <Dialog title={t("history-title")} onClose={props.onClose} busy={busy()} class="uf-dialog-wide">
      <form
        class="uf-history-filters"
        onSubmit={(event) => {
          event.preventDefault();
          load();
        }}
      >
        <label class="uf-request-field">
          <span>{t("history-search")}</span>
          <input
            type="search"
            value={text()}
            onInput={(event) => setText(event.currentTarget.value)}
          />
        </label>
        <label class="uf-request-field">
          <span>{t("history-status")}</span>
          <input
            type="number"
            min="100"
            max="599"
            value={status()}
            onInput={(event) => setStatus(event.currentTarget.value)}
          />
        </label>
        <label class="uf-request-field">
          <span>{t("history-method")}</span>
          <select value={method()} onChange={(event) => setMethod(event.currentTarget.value)}>
            <option value="">{t("history-any")}</option>
            <For each={["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"]}>
              {(value) => <option value={value}>{value}</option>}
            </For>
          </select>
        </label>
        <button type="submit" disabled={busy()}>
          {t("history-search-action")}
        </button>
        <button type="button" onClick={() => load()}>
          {t("history-refresh")}
        </button>
        <button type="button" class="uf-link" onClick={clear}>
          {t("history-clear")}
        </button>
      </form>
      <Show when={failure()}>
        {(reason) => (
          <p class="uf-error" role="alert">
            {error(reason())}
          </p>
        )}
      </Show>
      <Show when={notice()}>{(message) => <p role="status">{message()}</p>}</Show>
      <div class="uf-history-layout">
        <div class="uf-history-list">
          <Show when={!busy() && rows().length === 0}>
            <p class="uf-muted">{t("history-empty")}</p>
          </Show>
          <table class="uf-history-table">
            <thead>
              <tr>
                <th scope="col">{t("history-date")}</th>
                <th scope="col">{t("history-method")}</th>
                <th scope="col">{t("history-status")}</th>
                <th scope="col">{t("history-url")}</th>
                <th scope="col">{t("history-duration")}</th>
                <th scope="col">{t("history-size")}</th>
                <th scope="col">
                  <span class="uf-visually-hidden">{t("history-actions")}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              <For each={rows()}>
                {(row) => (
                  <tr classList={{ "uf-history-selected": detail()?.row.id === row.id }}>
                    <td>{date(row.sentAt)}</td>
                    <td>{row.method}</td>
                    <td>{row.status ?? "—"}</td>
                    <td class="uf-history-url">{row.url}</td>
                    <td>{formatMs(row.durationMs ?? 0)}</td>
                    <td>{formatSize(row.size ?? 0)}</td>
                    <td>
                      <button
                        type="button"
                        class="uf-link"
                        aria-label={t("history-row-open", { url: row.url })}
                        onClick={() => open(row)}
                      >
                        {t("history-open-row")}
                      </button>
                    </td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </div>
        <Show when={detail()}>
          {(entry) => (
            <section class="uf-history-detail" aria-label={t("history-detail")}>
              <h3>{t("history-detail")}</h3>
              <p class="uf-muted">
                {entry().row.method} {entry().row.url}
              </p>
              <div class="uf-dialog-actions">
                <button
                  type="button"
                  disabled={busy()}
                  onClick={() => replay(entry().row.id, "exact")}
                >
                  {t("history-replay-exact")}
                </button>
                <button
                  type="button"
                  disabled={busy() || !entry().row.itemId}
                  onClick={() => replay(entry().row.id, "currentEnvironment")}
                >
                  {t("history-replay-current")}
                </button>
              </div>
              <form
                class="uf-history-filters"
                onSubmit={(event) => {
                  event.preventDefault();
                  save(entry().row.id);
                }}
              >
                <label class="uf-request-field">
                  <span>{t("history-save-name")}</span>
                  <input
                    value={saveName()}
                    onInput={(event) => setSaveName(event.currentTarget.value)}
                  />
                </label>
                <button type="submit" disabled={busy() || !saveName().trim()}>
                  {t("history-save")}
                </button>
              </form>
              <h4>{t("history-request")}</h4>
              <pre class="uf-response-body" data-zone="output" tabIndex={0}>
                <code>{JSON.stringify(entry().request, null, 2)}</code>
              </pre>
              <h4>{t("history-response")}</h4>
              <Show
                when={entry().responseBody !== null && entry().responseBody !== undefined}
                fallback={<p class="uf-muted">{t("history-body-not-saved")}</p>}
              >
                <pre class="uf-response-body" data-zone="output" tabIndex={0}>
                  <code>{entry().responseBody}</code>
                </pre>
              </Show>
            </section>
          )}
        </Show>
      </div>
      <div class="uf-dialog-actions">
        <button type="button" onClick={props.onClose}>
          {t("collection-cancel")}
        </button>
      </div>
    </Dialog>
  );
}
