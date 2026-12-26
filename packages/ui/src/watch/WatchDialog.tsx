import { useEffect, useRef, useState } from "react";
import type { CoreError, WatchEvent, WatchRecord, WatchRun, WatchTarget } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { isRequestKind } from "../tree/TreePane";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Input, Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { PathField } from "../ui/path-field";
import { CellInput, RowsTable } from "../ui/table";

const ignore = () => {};

const failedRecord = (record: WatchRecord) =>
  Boolean(record.error) || record.summary.failed > 0 || record.summary.failedTests > 0;

/** `kind|path` de la liste des cibles → cible du cœur. */
function decodeTarget(value: string): WatchTarget {
  const at = value.indexOf("|");
  const kind = at < 0 ? "folder" : value.slice(0, at);
  const path = at < 0 ? value : value.slice(at + 1);
  if (kind === "automation") return { kind: "automation", path };
  if (kind === "request") return { kind: "request", path };
  return { kind: "folder", path };
}

/**
 * Mode watch (plan 40) : cible, déclencheurs, dernier résultat et tendance des
 * tests. La surveillance s'arrête à la fermeture du panneau.
 */
export function WatchDialog({ collectionId, onClose }: { collectionId: string; onClose(): void }) {
  const { i18n, transport, trees } = useApp();
  const { t } = i18n;
  const entries = useSignal(trees.get(collectionId).entries);
  const [targetKey, setTargetKey] = useState("folder|collection");
  const [collection, setCollection] = useState(true);
  const [paths, setPaths] = useState<readonly { path: string }[]>([]);
  const [intervalSeconds, setIntervalSeconds] = useState("");
  const [debounce, setDebounce] = useState("300");
  const watchIdRef = useRef<string | undefined>(undefined);
  const [running, setRunning] = useState(false);
  const [executing, setExecuting] = useState(false);
  const [last, setLast] = useState<WatchRecord>();
  const [history, setHistory] = useState<readonly WatchRecord[]>([]);
  const [regression, setRegression] = useState<readonly string[]>();
  const [error, setError] = useState<CoreError>();

  // La tendance enregistrée de la cible choisie, avant même de démarrer.
  useEffect(() => {
    let live = true;
    transport.watchHistory(collectionId, decodeTarget(targetKey), 50).then((records) => {
      if (!live) return;
      setHistory(records);
      setLast(records[0]);
      setRegression(undefined);
    }, ignore);
    return () => {
      live = false;
    };
  }, [transport, collectionId, targetKey]);

  // Le toast de régression s'efface seul.
  useEffect(() => {
    if (!regression) return;
    const timer = window.setTimeout(() => setRegression(undefined), 6000);
    return () => window.clearTimeout(timer);
  }, [regression]);

  // Fermer le panneau arrête la surveillance : aucune exécution orpheline.
  useEffect(
    () => () => {
      const id = watchIdRef.current;
      watchIdRef.current = undefined;
      if (id) void transport.watchStop(id).catch(ignore);
    },
    [transport],
  );

  const options = [
    { value: "folder|collection", label: t("watch-target-collection") },
    ...entries
      .filter(
        (entry) =>
          entry.kind === "folder" || entry.kind === "automation" || isRequestKind(entry.kind),
      )
      .map((entry) => ({
        value: `${entry.kind === "automation" ? "automation" : entry.kind === "folder" ? "folder" : "request"}|${entry.path}`,
        label: `${entry.name} — ${entry.path}`,
      })),
  ];

  const onEvent = (event: WatchEvent) => {
    if (event.event === "runStarted") {
      setExecuting(true);
    } else if (event.event === "runFinished") {
      setExecuting(false);
      setLast(event.record);
      setHistory((list) => [event.record, ...list].slice(0, 50));
      setError(undefined);
    } else if (event.event === "regression") {
      setRegression(event.tests);
    } else if (event.event === "failed") {
      setError(event.error);
      setRunning(false);
      setExecuting(false);
    } else if (event.event === "stopped") {
      setRunning(false);
      setExecuting(false);
    }
  };

  const start = async () => {
    if (running) return;
    setError(undefined);
    const seconds = intervalSeconds.trim();
    const interval = seconds === "" ? null : Math.round(Number(seconds) * 1000);
    const ms = Number(debounce);
    const run: WatchRun = {
      target: decodeTarget(targetKey),
      triggers: {
        collection,
        paths: paths.map(({ path }) => path.trim()).filter(Boolean),
        interval: interval !== null && Number.isFinite(interval) && interval > 0 ? interval : null,
      },
      debounce: Number.isFinite(ms) && ms > 0 ? ms : 300,
    };
    setRunning(true);
    setExecuting(true);
    try {
      const id = await transport.watchStart(collectionId, run, onEvent);
      watchIdRef.current = id;
    } catch (reason) {
      setError(reason as CoreError);
      setRunning(false);
      setExecuting(false);
    }
  };

  const stop = async () => {
    const id = watchIdRef.current;
    watchIdRef.current = undefined;
    setRunning(false);
    setExecuting(false);
    if (!id) return;
    try {
      await transport.watchStop(id);
    } catch (reason) {
      setError(reason as CoreError);
    }
  };

  const failures = last ? last.tests.filter((test) => !test.passed && !test.skipped) : [];

  return (
    <Dialog
      title={t("watch-title")}
      className="top-[8vh] max-h-[84vh] w-[min(760px,94vw)]"
      onClose={() => {
        void stop();
        onClose();
      }}
    >
      <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto pr-1">
        <Field label={t("watch-target")}>
          <Select
            value={targetKey}
            disabled={running}
            onChange={(event) => setTargetKey(event.target.value)}
          >
            {options.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </Select>
        </Field>
        <fieldset disabled={running} className="flex flex-col gap-2">
          <legend className="font-semibold">{t("watch-triggers")}</legend>
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={collection}
              onChange={(event) => setCollection(event.target.checked)}
            />
            {t("watch-trigger-collection")}
          </label>
          <RowsTable
            label={t("watch-trigger-paths")}
            columns={["watch-trigger-paths"]}
            rows={paths}
            blank={{ path: "" }}
            add={t("watch-trigger-add-path")}
            empty={t("watch-trigger-no-path")}
            reorder={false}
            onChange={setPaths}
          >
            {(row, update) => (
              <td>
                <PathField
                  as={CellInput}
                  aria-label={t("watch-trigger-path")}
                  value={row.path}
                  onChange={(path) => update({ path })}
                />
              </td>
            )}
          </RowsTable>
          <div className="flex flex-wrap gap-3">
            <Field label={t("watch-interval")}>
              <Input
                type="number"
                min={0}
                step="any"
                value={intervalSeconds}
                onChange={(event) => setIntervalSeconds(event.target.value)}
              />
            </Field>
            <Field label={t("watch-debounce")}>
              <Input
                type="number"
                min={0}
                step={50}
                value={debounce}
                onChange={(event) => setDebounce(event.target.value)}
              />
            </Field>
          </div>
        </fieldset>
        <div className="flex items-center gap-2">
          {running ? (
            <Button onClick={() => void stop()}>{t("watch-stop")}</Button>
          ) : (
            <Button variant="primary" onClick={() => void start()}>
              <Icon name="action.watch" />
              {t("watch-start")}
            </Button>
          )}
          {running && (
            <p role="status" className="text-fg-muted">
              {executing ? t("watch-executing") : t("watch-waiting")}
            </p>
          )}
        </div>
        <ErrorText error={error} />
        <section
          aria-label={t("watch-last")}
          className="flex flex-col gap-1 border-t border-border pt-3"
        >
          <h3 className="font-semibold">{t("watch-last")}</h3>
          {last ? (
            <>
              <p>
                {t("watch-summary", {
                  requests: last.summary.requests,
                  failed: last.summary.failed,
                  tests: last.summary.tests,
                  failedTests: last.summary.failedTests,
                })}
              </p>
              {last.error && <ErrorText error={last.error} />}
              {failures.length > 0 && (
                <div>
                  <h4 className="font-semibold">{t("watch-failed-tests")}</h4>
                  <ul>
                    {failures.map((test) => (
                      <li key={test.name} className="text-danger">
                        {[test.name, test.error].filter(Boolean).join(" — ")}
                      </li>
                    ))}
                  </ul>
                </div>
              )}
            </>
          ) : (
            <p className="text-fg-muted">{t("watch-no-result")}</p>
          )}
        </section>
        <section aria-label={t("watch-trend")} className="flex flex-col gap-1">
          <h3 className="font-semibold">{t("watch-trend")}</h3>
          {history.length === 0 ? (
            <p className="text-fg-muted">{t("watch-trend-empty")}</p>
          ) : (
            <>
              <p className="text-fg-muted">
                {t("watch-trend-summary", {
                  runs: history.length,
                  failed: history.filter(failedRecord).length,
                })}
              </p>
              <ol className="flex flex-wrap gap-1">
                {[...history].reverse().map((record) => {
                  const bad = failedRecord(record);
                  return (
                    <li
                      key={record.runId}
                      className={cn("size-3 rounded-sm", bad ? "bg-danger" : "bg-success")}
                    >
                      <span className="sr-only">
                        {t(bad ? "watch-trend-failed" : "watch-trend-passed")}
                      </span>
                    </li>
                  );
                })}
              </ol>
            </>
          )}
        </section>
      </div>
      <DialogActions>
        <Button
          onClick={() => {
            void stop();
            onClose();
          }}
        >
          {t("diagnostics-close")}
        </Button>
      </DialogActions>
      {regression && (
        <div
          role="alert"
          className="fixed right-4 bottom-4 z-[60] flex max-w-96 items-center gap-2 rounded-md border border-danger bg-bg-raised px-3 py-2 text-danger shadow-raised"
        >
          <Icon name="status.error" />
          <p className="min-w-0 flex-1 truncate">
            {t("watch-regression-toast", { tests: regression.join(", ") })}
          </p>
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("watch-toast-dismiss")}
            title={t("watch-toast-dismiss")}
            onClick={() => setRegression(undefined)}
          >
            <Icon name="action.close" />
          </Button>
        </div>
      )}
    </Dialog>
  );
}
