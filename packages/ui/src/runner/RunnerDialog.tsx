import { createMemo, createSignal, For, Show } from "solid-js";
import type { CoreError, IndexEntry, ItemResult, RunData, RunEvent, RunSummary } from "../bindings";
import { useApp } from "../context";
import { Dialog } from "../shell/Dialog";

/** Types de fichiers exécutables par le runner. */
const RUNNABLE = new Set(["request", "graphql", "soap"]);

/** Format de rapport proposé à l'enregistrement. */
const FORMATS = ["json", "junit", "html", "cli"] as const;
type Format = (typeof FORMATS)[number];

const EXTENSION: Record<Format, string> = {
  json: "json",
  junit: "xml",
  html: "html",
  cli: "txt",
};

/**
 * Écran de lancement du Collection Runner (plan 30) : choix et ordre des
 * requêtes, itérations, données, délai, persistance, arrêt au premier échec,
 * puis progression en direct, résultats filtrables et rapports.
 */
export function RunnerDialog(props: { collectionId: string; onClose(): void }) {
  const { i18n, transport, trees } = useApp();
  const { t, error } = i18n;
  const tree = trees.get(props.collectionId);

  const runnable = createMemo(() => tree.entries().filter((e) => RUNNABLE.has(e.kind)));
  // Ordre d'exécution : les chemins choisis, dans l'ordre voulu par l'utilisateur.
  const [order, setOrder] = createSignal<string[]>([]);
  const [chosen, setChosen] = createSignal<ReadonlySet<string>>(new Set());
  const rows = createMemo<IndexEntry[]>(() => {
    const byPath = new Map(runnable().map((entry) => [entry.path, entry]));
    const listed = order().flatMap((path) => byPath.get(path) ?? []);
    const rest = runnable().filter((entry) => !order().includes(entry.path));
    return [...listed, ...rest];
  });

  const [iterations, setIterations] = createSignal(1);
  const [delay, setDelay] = createSignal(0);
  const [persist, setPersist] = createSignal(false);
  const [bail, setBail] = createSignal(false);
  const [data, setData] = createSignal<RunData | null>(null);

  const [runId, setRunId] = createSignal<string>();
  const [running, setRunning] = createSignal(false);
  const [total, setTotal] = createSignal(0);
  const [results, setResults] = createSignal<ItemResult[]>([]);
  const [summary, setSummary] = createSignal<RunSummary>();
  const [onlyFailures, setOnlyFailures] = createSignal(false);
  const [failure, setFailure] = createSignal<CoreError>();
  const [status, setStatus] = createSignal("");

  const selected = () => rows().filter((entry) => chosen().has(entry.path));
  const failed = (result: ItemResult) =>
    !result.skipped && (Boolean(result.error) || result.tests.some((test) => !test.passed));
  const shown = createMemo(() => (onlyFailures() ? results().filter(failed) : results()));

  const toggle = (path: string) => {
    const next = new Set(chosen());
    if (!next.delete(path)) next.add(path);
    setChosen(next);
    setOrder(rows().map((entry) => entry.path));
  };
  const move = (path: string, by: 1 | -1) => {
    const current = rows().map((entry) => entry.path);
    const at = current.indexOf(path);
    const to = at + by;
    if (at < 0 || to < 0 || to >= current.length) return;
    current.splice(to, 0, ...current.splice(at, 1));
    setOrder(current);
  };

  const pickData = () => {
    setFailure(undefined);
    transport
      .runPickData()
      .then((picked) => {
        if (picked) setData(picked);
      })
      .catch((reason: CoreError) => setFailure(reason));
  };

  const start = (paths: string[]) => {
    if (paths.length === 0) {
      setStatus(t("runner-empty"));
      return;
    }
    setStatus("");
    setFailure(undefined);
    setResults([]);
    setSummary(undefined);
    setRunning(true);
    setTotal(paths.length * Math.max(1, iterations()));
    transport
      .runStart(
        props.collectionId,
        {
          items: paths,
          iterations: Math.max(1, iterations()),
          data: data(),
          delayMs: Math.max(0, delay()),
          persistVariables: persist(),
          bail: bail(),
          environment: null,
        },
        (event: RunEvent) => {
          if (event.event === "itemDone") setResults((old) => [...old, event.result]);
          else if (event.event === "finished") {
            setSummary(event);
            setRunning(false);
          }
        },
      )
      .then(setRunId)
      .catch((reason: CoreError) => {
        setFailure(reason);
        setRunning(false);
      });
  };

  const cancel = () => {
    const id = runId();
    if (id) void transport.runCancel(id);
  };

  const rerunFailures = () => {
    const paths = [
      ...new Set(
        results()
          .filter(failed)
          .map((result) => result.id),
      ),
    ];
    setChosen(new Set(paths));
    setOrder(paths);
    start(paths);
  };

  const saveReport = (format: Format) => {
    const id = runId();
    if (!id) return;
    setFailure(undefined);
    transport
      .runReport(id, format)
      .then((text) => transport.saveText(`run.${EXTENSION[format]}`, text))
      .then((saved) => setStatus(saved ? t("runner-report-saved") : ""))
      .catch((reason: CoreError) => setFailure(reason));
  };

  const state = (result: ItemResult) =>
    result.skipped
      ? t("runner-state-skipped")
      : failed(result)
        ? t("runner-state-failed")
        : t("runner-state-passed");

  return (
    <Dialog
      title={t("runner-title")}
      onClose={props.onClose}
      busy={running()}
      class="uf-dialog-wide"
    >
      <fieldset class="uf-runner-items">
        <legend>{t("runner-requests")}</legend>
        <p>
          <button
            type="button"
            onClick={() => {
              setChosen(new Set(rows().map((entry) => entry.path)));
              setOrder(rows().map((entry) => entry.path));
            }}
          >
            {t("runner-select-all")}
          </button>
          <button type="button" onClick={() => setChosen(new Set())}>
            {t("runner-select-none")}
          </button>
        </p>
        <ol class="uf-runner-list">
          <For each={rows()}>
            {(entry) => (
              <li>
                <label>
                  <input
                    type="checkbox"
                    checked={chosen().has(entry.path)}
                    onChange={() => toggle(entry.path)}
                  />
                  <span>{entry.name}</span>
                </label>
                <button
                  type="button"
                  class="uf-link"
                  aria-label={`${t("runner-move-up")} ${entry.name}`}
                  onClick={() => move(entry.path, -1)}
                >
                  ↑
                </button>
                <button
                  type="button"
                  class="uf-link"
                  aria-label={`${t("runner-move-down")} ${entry.name}`}
                  onClick={() => move(entry.path, 1)}
                >
                  ↓
                </button>
              </li>
            )}
          </For>
        </ol>
      </fieldset>

      <div class="uf-runner-options">
        <label class="uf-request-field">
          <span>{t("runner-iterations")}</span>
          <input
            type="number"
            min="1"
            value={iterations()}
            onInput={(event) => setIterations(Number(event.currentTarget.value) || 1)}
          />
        </label>
        <label class="uf-request-field">
          <span>{t("runner-delay")}</span>
          <input
            type="number"
            min="0"
            value={delay()}
            onInput={(event) => setDelay(Number(event.currentTarget.value) || 0)}
          />
        </label>
        <p class="uf-runner-data">
          <span>{t("runner-data")}</span>
          <button type="button" onClick={pickData}>
            {t("runner-data-pick")}
          </button>
          <Show when={data()} fallback={<span class="uf-muted">{t("runner-data-none")}</span>}>
            {(picked) => (
              <>
                <span>{picked().name}</span>
                <button type="button" class="uf-link" onClick={() => setData(null)}>
                  {t("runner-data-clear")}
                </button>
              </>
            )}
          </Show>
        </p>
        <label>
          <input
            type="checkbox"
            checked={persist()}
            onChange={(event) => setPersist(event.currentTarget.checked)}
          />
          <span>{t("runner-persist")}</span>
        </label>
        <label>
          <input
            type="checkbox"
            checked={bail()}
            onChange={(event) => setBail(event.currentTarget.checked)}
          />
          <span>{t("runner-bail")}</span>
        </label>
      </div>

      <p class="uf-runner-actions">
        <Show
          when={running()}
          fallback={
            <button
              type="button"
              class="uf-primary"
              onClick={() => start(selected().map((entry) => entry.path))}
            >
              {t("runner-start")}
            </button>
          }
        >
          <button type="button" onClick={cancel}>
            {t("runner-cancel")}
          </button>
        </Show>
        <Show when={results().some(failed) && !running()}>
          <button type="button" onClick={rerunFailures}>
            {t("runner-rerun-failures")}
          </button>
        </Show>
      </p>

      <Show when={running()}>
        <p role="status">{t("runner-running", { done: results().length, total: total() })}</p>
        <progress
          aria-label={t("runner-progress")}
          max={total()}
          value={results().length}
        ></progress>
      </Show>

      <Show when={failure()}>
        {(reason) => (
          <p class="uf-error" role="alert">
            {error(reason())}
          </p>
        )}
      </Show>
      <p class="uf-muted" role="status">
        {status()}
      </p>

      <Show when={summary()}>
        {(done) => (
          <>
            <p>
              {t("runner-summary", {
                requests: done().requests,
                passed: done().passed,
                failed: done().failed,
                skipped: done().skipped,
                tests: done().tests,
                failedTests: done().failedTests,
              })}
            </p>
            <Show when={done().stopped}>
              <p class="uf-warning">{t("runner-stopped")}</p>
            </Show>
            <p class="uf-runner-reports">
              <span>{t("runner-report")}</span>
              <For each={FORMATS}>
                {(format) => (
                  <button type="button" class="uf-link" onClick={() => saveReport(format)}>
                    {format}
                  </button>
                )}
              </For>
            </p>
          </>
        )}
      </Show>

      <Show when={results().length > 0}>
        <label>
          <input
            type="checkbox"
            checked={onlyFailures()}
            onChange={(event) => setOnlyFailures(event.currentTarget.checked)}
          />
          <span>{t("runner-only-failures")}</span>
        </label>
        <table class="uf-runner-results">
          <caption>{t("runner-results")}</caption>
          <thead>
            <tr>
              <th scope="col">{t("runner-iteration", { number: "#" })}</th>
              <th scope="col">{t("runner-request")}</th>
              <th scope="col">{t("runner-state")}</th>
              <th scope="col">{t("runner-tests")}</th>
            </tr>
          </thead>
          <tbody>
            <For each={shown()}>
              {(result) => (
                <tr classList={{ "uf-runner-failed": failed(result) }}>
                  <td>{result.iteration + 1}</td>
                  <td>{result.name}</td>
                  <td>{state(result)}</td>
                  <td>
                    <For each={result.tests}>
                      {(test) => (
                        <span classList={{ "uf-error": !test.passed && !test.skipped }}>
                          {test.name}
                          {test.error ? ` — ${test.error}` : ""}
                        </span>
                      )}
                    </For>
                    <Show when={result.error}>
                      {(reason) => (
                        <span class="uf-error">{error({ code: reason(), args: {} })}</span>
                      )}
                    </Show>
                  </td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </Show>
    </Dialog>
  );
}
