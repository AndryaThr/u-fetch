import { createEffect, createSignal, For, onCleanup, Show } from "solid-js";
import { useApp } from "../context";
import { formatMs, formatSize, bodyUrl, statusColor, type ResponseViewState } from "./response";

const MAX_PREVIEW = 1_000_000;

interface BodyView {
  loading: boolean;
  text?: string;
  error?: string;
  loaded?: number;
  total?: number;
}

/** Affichage minimal de la réponse (statut, en-têtes, body brut) ; le plan 17 l'enrichit. */
export function ResponsePane(props: { state: ResponseViewState; execId?: number }) {
  const { t, error } = useApp().i18n;
  const [view, setView] = createSignal<"body" | "headers">("body");
  const [body, setBody] = createSignal<BodyView>({ loading: false });

  createEffect(() => {
    const state = props.state;
    const id = props.execId;
    if (state.phase !== "done" || !state.meta || id === undefined) {
      setBody({ loading: false });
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
        const text = new TextDecoder().decode(buffer);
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

  return (
    <section class="uf-response" aria-label={t("request-response")} data-zone="ui">
      <header class="uf-response-head">
        <h2>{t("request-response")}</h2>
      </header>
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
              <Show when={meta().remoteIp}>{(ip) => <span class="uf-muted">{ip()}</span>}</Show>
              <Show when={meta().redirects > 0}>
                <span class="uf-muted">
                  {t("request-response-redirects", { count: meta().redirects })}
                </span>
              </Show>
            </p>
            <div class="uf-response-tabs" role="tablist" aria-label={t("request-response")}>
              <button
                type="button"
                role="tab"
                aria-selected={view() === "body"}
                onClick={() => setView("body")}
              >
                {t("request-tab-body")}
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={view() === "headers"}
                onClick={() => setView("headers")}
              >
                {t("request-tab-headers")}
              </button>
            </div>
            <Show when={view() === "body"}>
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
              <Show when={!body().loading && body().text !== undefined}>
                <Show
                  when={(body().text ?? "") !== ""}
                  fallback={<p class="uf-muted">{t("request-response-body-empty")}</p>}
                >
                  <pre class="uf-response-body" data-zone="output" tabIndex={0}>
                    {body().text}
                  </pre>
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
          </>
        )}
      </Show>
    </section>
  );
}
