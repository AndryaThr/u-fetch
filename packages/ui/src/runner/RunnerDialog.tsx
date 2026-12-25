import { useState } from "react";
import type { CoreError, IndexEntry, ItemResult, RunData, RunSummary } from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { isRequestKind } from "../tree/TreePane";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Input } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { DataTable } from "../ui/table";
import { Split } from "../ui/split";

const EXTENSION = { json: "json", junit: "xml", html: "html", cli: "txt" } as const;
type Format = keyof typeof EXTENSION;
const FORMATS = Object.keys(EXTENSION) as Format[];
const section =
  "flex flex-col gap-2 border-b border-border py-3 first:pt-0 last:border-b-0 last:pb-0";

const failed = (result: ItemResult) =>
  !result.skipped &&
  (Boolean(result.error) || result.tests.some((test) => !test.passed && !test.skipped));

/**
 * Collection Runner (plan 30) : choix et ordre des requêtes, itérations, données,
 * progression en direct, résultats filtrables et rapports.
 */
export function RunnerDialog({ collectionId, onClose }: { collectionId: string; onClose(): void }) {
  const { i18n, transport, trees } = useApp();
  const { t } = i18n;
  const runnable = useSignal(trees.get(collectionId).entries).filter((e) => isRequestKind(e.kind));
  const [order, setOrder] = useState<readonly string[]>([]);
  const [drag, setDrag] = useState<number>();
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [iterations, setIterations] = useState(1);
  const [delayMs, setDelayMs] = useState(0);
  const [persistVariables, setPersist] = useState(false);
  const [bail, setBail] = useState(false);
  const [data, setData] = useState<RunData | null>(null);
  const [runId, setRunId] = useState<string>();
  const [running, setRunning] = useState(false);
  const [total, setTotal] = useState(0);
  const [results, setResults] = useState<readonly ItemResult[]>([]);
  const [summary, setSummary] = useState<RunSummary>();
  const [onlyFailures, setOnlyFailures] = useState(false);
  const [error, setError] = useState<CoreError>();
  const [status, setStatus] = useState("");

  // Ordre voulu d'abord, puis les requêtes ajoutées depuis.
  const byPath = new Map(runnable.map((entry) => [entry.path, entry]));
  const rows: IndexEntry[] = [
    ...order.flatMap((path) => byPath.get(path) ?? []),
    ...runnable.filter((entry) => !order.includes(entry.path)),
  ];

  const move = (from: number, to: number) => {
    const next = rows.map((entry) => entry.path);
    next.splice(to, 0, ...next.splice(from, 1));
    setOrder(next);
  };
  const start = (items: string[]) => {
    if (items.length === 0) {
      setStatus(t("runner-empty"));
      return;
    }
    setStatus("");
    setError(undefined);
    setResults([]);
    setSummary(undefined);
    setRunId(undefined);
    setRunning(true);
    setTotal(items.length * iterations);
    transport
      .runStart(
        collectionId,
        { items, iterations, data, delayMs, persistVariables, bail, environment: null },
        (event) => {
          if (event.event === "itemDone") setResults((list) => [...list, event.result]);
          else if (event.event === "finished") {
            setSummary(event);
            setRunning(false);
          }
        },
      )
      .then(setRunId)
      .catch((reason: CoreError) => {
        setError(reason);
        setRunning(false);
      });
  };
  const report = async (format: Format) => {
    if (!runId) return;
    setError(undefined);
    try {
      const text = await transport.runReport(runId, format);
      const saved = await transport.saveText(`run.${EXTENSION[format]}`, text);
      setStatus(saved ? t("runner-report-saved") : "");
    } catch (reason) {
      setError(reason as CoreError);
    }
  };
  const failures = [...new Set(results.filter(failed).map((result) => result.id))];
  const check = (label: string, value: boolean, set: (value: boolean) => void) => (
    <label className="flex items-center gap-2">
      <input type="checkbox" checked={value} onChange={(e) => set(e.target.checked)} />
      {t(label)}
    </label>
  );

  return (
    <Dialog
      title={t("runner-title")}
      className="top-[6vh] h-[86vh] max-h-[86vh] w-[min(1080px,94vw)]"
      onClose={() => {
        // Une exécution s'arrête par son bouton, pas en fermant par mégarde.
        if (!running) onClose();
      }}
    >
      <Split id="runner" size={352}>
        <div className="flex min-w-0 flex-1 flex-col overflow-auto pr-3">
          <section className={cn(section, "min-h-48 flex-1")}>
            <div className="flex items-center gap-2">
              <h3 className="flex-1 font-semibold">{t("runner-requests")}</h3>
              <Button
                variant="ghost"
                onClick={() => setChosen(new Set(rows.map((entry) => entry.path)))}
              >
                {t("runner-select-all")}
              </Button>
              <Button variant="ghost" onClick={() => setChosen(new Set())}>
                {t("runner-select-none")}
              </Button>
            </div>
            <ol tabIndex={0} className="min-h-0 flex-1 overflow-auto">
              {rows.map((entry, index) => (
                <li
                  key={entry.path}
                  draggable
                  onDragStart={(event) => {
                    setDrag(index);
                    event.dataTransfer.setData("text/plain", entry.name);
                    event.dataTransfer.effectAllowed = "move";
                  }}
                  onDragOver={(event) => drag !== undefined && event.preventDefault()}
                  onDrop={(event) => {
                    event.preventDefault();
                    if (drag !== undefined) move(drag, index);
                    setDrag(undefined);
                  }}
                  onDragEnd={() => setDrag(undefined)}
                  className={cn(
                    "flex h-row items-center gap-1",
                    drag === index && "bg-bg-selected",
                  )}
                >
                  <label className="flex min-w-0 flex-1 items-center gap-2">
                    <input
                      type="checkbox"
                      checked={chosen.has(entry.path)}
                      onChange={(e) => {
                        const next = new Set(chosen);
                        if (e.target.checked) next.add(entry.path);
                        else next.delete(entry.path);
                        setChosen(next);
                      }}
                    />
                    <span className="truncate">{entry.name}</span>
                  </label>
                  <Button
                    variant="ghost"
                    size="icon"
                    disabled={index === 0}
                    aria-label={`${t("runner-move-up")} ${entry.name}`}
                    onClick={() => move(index, index - 1)}
                  >
                    ↑
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon"
                    disabled={index === rows.length - 1}
                    aria-label={`${t("runner-move-down")} ${entry.name}`}
                    onClick={() => move(index, index + 1)}
                  >
                    ↓
                  </Button>
                </li>
              ))}
            </ol>
          </section>
          <section className={cn(section, "shrink-0")}>
            <Field label={t("runner-iterations")}>
              <Input
                type="number"
                min={1}
                value={iterations}
                onChange={(e) =>
                  setIterations(Math.max(1, Math.trunc(Number(e.target.value)) || 1))
                }
              />
            </Field>
            <Field label={t("runner-delay")}>
              <Input
                type="number"
                min={0}
                value={delayMs}
                onChange={(e) => setDelayMs(Math.max(0, Math.trunc(Number(e.target.value)) || 0))}
              />
            </Field>
            <div className="flex items-center gap-2">
              <span className="flex-1 truncate">
                {t("runner-data")}{" "}
                <span className="text-fg-muted">{data?.name ?? t("runner-data-none")}</span>
              </span>
              {data && (
                <Button variant="ghost" onClick={() => setData(null)}>
                  {t("runner-data-clear")}
                </Button>
              )}
              <Button
                onClick={() => {
                  setError(undefined);
                  transport
                    .runPickData()
                    .then((picked) => picked && setData(picked))
                    .catch((reason: CoreError) => setError(reason));
                }}
              >
                {t("runner-data-pick")}
              </Button>
            </div>
            {check("runner-persist", persistVariables, setPersist)}
            {check("runner-bail", bail, setBail)}
          </section>
        </div>
        <section className="flex min-w-0 flex-1 flex-col gap-2 pl-3">
          <div className="flex flex-wrap items-center gap-2">
            {running ? (
              <Button
                disabled={!runId}
                onClick={() => {
                  if (runId) transport.runCancel(runId).catch(setError);
                }}
              >
                {t("runner-cancel")}
              </Button>
            ) : (
              <Button
                variant="primary"
                onClick={() =>
                  start(rows.filter((row) => chosen.has(row.path)).map((row) => row.path))
                }
              >
                {t("runner-start")}
              </Button>
            )}
            {!running && failures.length > 0 && (
              <Button onClick={() => start(failures)}>{t("runner-rerun-failures")}</Button>
            )}
            {results.length > 0 && check("runner-only-failures", onlyFailures, setOnlyFailures)}
          </div>
          {running && (
            <progress
              className="w-full accent-accent"
              aria-label={t("runner-progress")}
              max={total}
              value={results.length}
            />
          )}
          <p role="status" className="text-fg-muted empty:hidden">
            {running ? t("runner-running", { done: results.length, total }) : status}
          </p>
          <ErrorText error={error} />
          {summary && (
            <>
              <p>
                {t("runner-summary", {
                  requests: summary.requests,
                  passed: summary.passed,
                  failed: summary.failed,
                  skipped: summary.skipped,
                  tests: summary.tests,
                  failedTests: summary.failedTests,
                })}
              </p>
              {summary.stopped && <p className="text-warning">{t("runner-stopped")}</p>}
              <p className="flex items-center gap-1">
                {t("runner-report")}
                {FORMATS.map((format) => (
                  <Button key={format} variant="ghost" onClick={() => void report(format)}>
                    {format}
                  </Button>
                ))}
              </p>
            </>
          )}
          {results.length > 0 && (
            <div className="min-h-0 flex-1 overflow-auto">
              <DataTable
                label={t("runner-results")}
                columns={["runner-iterations", "runner-request", "runner-state", "runner-tests"]}
              >
                {(onlyFailures ? results.filter(failed) : results).map((result) => {
                  const state = result.skipped ? "skipped" : failed(result) ? "failed" : "passed";
                  return (
                    <tr
                      key={`${result.iteration}:${result.index}`}
                      className="border-b border-border align-top"
                    >
                      <td className="p-2">{result.iteration + 1}</td>
                      <td className="p-2">{result.name}</td>
                      <td
                        className={cn(
                          "p-2",
                          state === "passed" && "text-success",
                          state === "failed" && "text-danger",
                        )}
                      >
                        {t(`runner-state-${state}`)}
                      </td>
                      <td className="p-2">
                        {result.tests.map((test, index) => (
                          <span
                            key={index}
                            className={cn("block", !test.passed && !test.skipped && "text-danger")}
                          >
                            {[test.name, test.error].filter(Boolean).join(" — ")}
                          </span>
                        ))}
                        {result.error && (
                          <span className="text-danger">{i18n.error(result.error)}</span>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </DataTable>
            </div>
          )}
        </section>
      </Split>
      <DialogActions>
        <Button disabled={running} onClick={onClose}>
          {t("diagnostics-close")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
