import { useEffect, useMemo, useState } from "react";
import type {
  AutomationReport,
  CoreError,
  LoopSummary,
  OutputResult,
  StepResponse,
  StepResult,
  StepState,
} from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Empty } from "../ui/empty";
import { Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { DataTable } from "../ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import { leavesOf, type ExtractorDraft } from "./model";
import type { AutomationRun, AutomationRunState, Iteration } from "./runs";

export const stateColor = (state: StepState) =>
  state === "passed"
    ? "text-success"
    : state === "failed" || state === "timeout"
      ? "text-danger"
      : "text-fg-muted";

const EXTENSION = { json: "json", junit: "xml", html: "html", cli: "txt" } as const;
type Format = keyof typeof EXTENSION;

/** Durée lisible : millisecondes, puis secondes. */
export function useDuration() {
  const { t } = useApp().i18n;
  return (ms: number | null | undefined) => {
    const value = ms ?? 0;
    return value < 1000
      ? t("automation-ms", { value: Math.round(value) })
      : t("automation-seconds", { value: Math.round(value / 100) / 10 });
  };
}

/** « Itération 3 sur 8 », ou sans le total s'il n'est pas connu. */
export function useIteration() {
  const { t } = useApp().i18n;
  return ({ index, count, page }: Pick<Iteration, "index" | "count" | "page">) => {
    // Le maximum de pages n'est pas leur nombre.
    if (page) return t("automation-page", { index: index + 1 });
    return count === null
      ? t("automation-iteration", { index: index + 1 })
      : t("automation-iteration-of", { index: index + 1, count });
  };
}

/** Temps restant avant `until`, rafraîchi tant qu'il est affiché. */
export function Countdown({ waiting }: { waiting: NonNullable<AutomationRunState["waiting"]> }) {
  const { t } = useApp().i18n;
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 100);
    return () => clearInterval(timer);
  }, []);
  const seconds = (Math.max(0, waiting.until - now) / 1000).toFixed(1);
  return <>{t(`automation-waiting-${waiting.reason}`, { seconds })}</>;
}

/** Chronologie de l'exécution, comparée à la précédente, et réponses reçues. */
export function RunPane({
  collectionId,
  automationId,
  run,
  selected,
  onSelect,
  onExtract,
}: {
  collectionId: string;
  automationId: string;
  run: AutomationRun;
  /** Étape choisie dans la liste. */
  selected?: string;
  onSelect(step: string): void;
  onExtract(name: string, extractor: ExtractorDraft): void;
}) {
  const { i18n } = useApp();
  const { t } = i18n;
  const state = useSignal(run.state);
  const [shownId, setShownId] = useState<string>();
  // Une nouvelle exécution ramène à elle.
  const [seenRun, setSeenRun] = useState(state.running);
  if (seenRun !== state.running) {
    setSeenRun(state.running);
    if (state.running) setShownId(undefined);
  }

  return (
    <Tabs defaultValue="timeline">
      <TabsList aria-label={t("automation-run")} className="border-b border-border px-1">
        <TabsTrigger value="timeline">{t("automation-timeline")}</TabsTrigger>
        <TabsTrigger value="response">{t("automation-response")}</TabsTrigger>
      </TabsList>
      <TabsContent value="timeline" className="flex flex-col">
        <Timeline state={state} shownId={shownId} onShow={setShownId} onSelect={onSelect} />
      </TabsContent>
      <TabsContent value="response" className="flex flex-col">
        <Response
          key={`${selected}:${state.results.length}:${state.running}`}
          collectionId={collectionId}
          automationId={automationId}
          step={selected}
          onExtract={onExtract}
        />
      </TabsContent>
    </Tabs>
  );
}

/** Même étape, même itération, d'une exécution à l'autre. */
const passOf = ({ step, iteration, summary }: StepResult) =>
  `${step}:${iteration?.join(".") ?? ""}:${summary ? (summary.pages ? "pages" : "loop") : ""}`;

/** Passages de chaque étape, hors reconnexions. */
const byPass = (report: AutomationReport | undefined) =>
  new Map(report?.steps.filter((s) => !s.rerun).map((s) => [passOf(s), s]));

/** Lignes affichées d'abord, puis ajoutées à la demande : une boucle en a des milliers. */
const SHOWN_ROWS = 200;

function Timeline({
  state,
  shownId,
  onShow,
  onSelect,
}: {
  state: AutomationRunState;
  shownId?: string;
  onShow(runId: string): void;
  onSelect(step: string): void;
}) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  const duration = useDuration();
  const index = Math.max(
    0,
    state.past.findIndex((report) => report.runId === shownId),
  );
  // En cours, ou refusée avant de commencer : rien d'enregistré à montrer.
  const live = state.running || (state.error !== undefined && !shownId);
  const report = live ? undefined : state.past[index];
  const compared = live ? state.past[0] : state.past[index + 1];
  const previous = useMemo(() => byPass(compared), [compared]);
  const steps = report?.steps ?? (live ? state.results : []);
  const [wanted, setWanted] = useState(SHOWN_ROWS);
  const hidden = Math.max(0, steps.length - wanted);
  const iteration = useIteration();
  const open = Object.entries(state.iterations);
  const dates = new Intl.DateTimeFormat(language, { dateStyle: "short", timeStyle: "medium" });

  return (
    <>
      {state.error && (
        <div className="p-3">
          <ErrorText error={state.error} />
        </div>
      )}
      {!state.running && state.past.length > 0 && (
        <div className="flex shrink-0 flex-wrap items-center gap-2 px-3 py-2">
          <Select
            aria-label={t("automation-past")}
            value={report?.runId ?? ""}
            onChange={(e) => onShow(e.target.value)}
          >
            {live && <option value="">{t("automation-past-pick")}</option>}
            {state.past.map((past) => (
              <option key={past.runId} value={past.runId}>
                {dates.format(past.startedAt ?? 0)}
              </option>
            ))}
          </Select>
          {report && (
            <p role="status" className="flex-1">
              {t(`automation-outcome-${report.outcome}`, { duration: duration(report.durationMs) })}
            </p>
          )}
          {report && index === 0 && <Reports runId={report.runId} />}
        </div>
      )}
      {!!report?.outputs?.length && <Outputs outputs={report.outputs} />}
      {steps.length === 0 && !state.running ? (
        !state.error && <Empty illustration="empty-search" text={t("automation-run-empty")} />
      ) : (
        <>
          {hidden > 0 && (
            <p className="flex items-center gap-2 px-3 text-fg-muted">
              {t("automation-timeline-hidden", { count: hidden })}
              <Button variant="ghost" onClick={() => setWanted((n) => n + SHOWN_ROWS)}>
                {t("automation-timeline-more")}
              </Button>
            </p>
          )}
          <DataTable
            label={t("automation-timeline")}
            columns={[
              "automation-step",
              "automation-state",
              "automation-status",
              "automation-duration",
              "automation-previous",
              "automation-values",
            ]}
          >
            {steps.slice(hidden).map((result, i) => (
              <ResultRow
                key={hidden + i}
                result={result}
                previous={result.rerun ? undefined : previous.get(passOf(result))}
                onSelect={onSelect}
              />
            ))}
            {state.running && state.step && (
              <tr className="border-b border-border">
                <td className="p-2">
                  {state.step.id}
                  {open.map(([key, current]) => {
                    const step = key.replace("#page", "");
                    return (
                      <span key={key} className="block text-fg-muted">
                        {step === state.step?.id
                          ? iteration(current)
                          : `${step} · ${iteration(current)}`}
                      </span>
                    );
                  })}
                </td>
                <td className="p-2 text-accent" colSpan={5}>
                  {state.waiting ? (
                    <Countdown waiting={state.waiting} />
                  ) : (
                    t(state.paused ? "automation-paused" : "automation-sending", {
                      attempt: state.step.attempt,
                    })
                  )}
                </td>
              </tr>
            )}
          </DataTable>
        </>
      )}
    </>
  );
}

/** Au-delà, les fichiers écrits page par page ne sont que comptés. */
const SHOWN_FILES = 20;

/** Fichiers écrits par l'exécution ; ceux qui ont échoué d'abord. */
function Outputs({ outputs }: { outputs: readonly OutputResult[] }) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  const ordered = [...outputs].sort((a, b) => Number(!!b.error) - Number(!!a.error));
  const hidden = outputs.length - SHOWN_FILES;
  const number = new Intl.NumberFormat(language);
  return (
    <ul aria-label={t("automation-outputs")} className="px-3 pb-2">
      {ordered.slice(0, SHOWN_FILES).map(({ file, items, bytes, error }, i) => (
        <li key={i} className="flex flex-wrap gap-x-3">
          <span className="break-all">{file}</span>
          {error ? (
            <ErrorText error={error} />
          ) : (
            <span className="text-fg-muted">
              {t("automation-output-written", {
                count: items ?? 0,
                size: number.format(Math.ceil((bytes ?? 0) / 1024)),
              })}
            </span>
          )}
        </li>
      ))}
      {hidden > 0 && (
        <li className="text-fg-muted">{t("automation-outputs-hidden", { count: hidden })}</li>
      )}
    </ul>
  );
}

function ResultRow({
  result,
  previous,
  onSelect,
}: {
  result: StepResult;
  previous?: StepResult;
  onSelect(step: string): void;
}) {
  const { i18n } = useApp();
  const { t } = i18n;
  const duration = useDuration();
  const loopText = ({ iterations, failed, collected, pages }: LoopSummary) =>
    [
      t(pages ? "automation-pages" : "automation-iterations", { count: iterations }),
      failed !== 0 && t("automation-iterations-failed", { count: failed }),
      collected != null && t("automation-collected", { count: collected }),
    ]
      .filter(Boolean)
      .join(" · ");
  const delta = previous && Math.round((result.durationMs ?? 0) - (previous.durationMs ?? 0));
  const changed =
    previous && (previous.state !== result.state || previous.status !== result.status);
  return (
    <tr className="border-b border-border align-top">
      <td className="p-2">
        <button
          type="button"
          className="cursor-pointer text-left hover:underline"
          title={result.name}
          onClick={() => onSelect(result.step)}
        >
          {result.step}
        </button>
        {!!result.iteration?.length && (
          <span className="text-fg-muted"> [{result.iteration.map((i) => i + 1).join(".")}]</span>
        )}
        {result.rerun && <span className="block text-fg-muted">{t("automation-rerun")}</span>}
      </td>
      <td className={cn("p-2", stateColor(result.state))}>
        {t(`automation-state-${result.state}`)}
        {result.attempts > 1 && (
          <span className="block text-fg-muted">
            {t("automation-attempts", { count: result.attempts })}
          </span>
        )}
      </td>
      <td className="p-2">{result.status ?? "—"}</td>
      <td className="p-2 whitespace-nowrap">{duration(result.durationMs)}</td>
      <td className="p-2 whitespace-nowrap text-fg-muted">
        {previous && delta !== undefined ? (
          <>
            {t("automation-delta", { value: delta > 0 ? `+${delta}` : String(delta) })}
            {changed && (
              <span className={cn("block", stateColor(previous.state))}>
                {[t(`automation-state-${previous.state}`), previous.status]
                  .filter(Boolean)
                  .join(" ")}
              </span>
            )}
          </>
        ) : (
          "—"
        )}
      </td>
      <td className="p-2">
        {result.summary && <span className="block">{loopText(result.summary)}</span>}
        {result.error && <ErrorText error={result.error} />}
        {result.tests.map((test, i) => (
          <span key={i} className={cn("block", !test.passed && !test.skipped && "text-danger")}>
            {[test.name, test.error].filter(Boolean).join(" — ")}
          </span>
        ))}
        {result.extracts.map(({ name, value }) => (
          <span key={name} className="block break-all">
            <span className="text-fg-muted">{name}</span> {value}
          </span>
        ))}
      </td>
    </tr>
  );
}

/** Rapports de la dernière exécution, si elle a eu lieu depuis le démarrage de l'app. */
function Reports({ runId }: { runId: string }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [error, setError] = useState<CoreError>();
  const save = (format: Format) => {
    setError(undefined);
    transport
      .runReport(runId, format)
      .then((text) => transport.saveText(`automation.${EXTENSION[format]}`, text))
      .catch((reason: CoreError) => setError(reason));
  };
  return (
    <span className="flex items-center gap-1">
      {t("runner-report")}
      {(Object.keys(EXTENSION) as Format[]).map((format) => (
        <Button key={format} variant="ghost" onClick={() => save(format)}>
          {format}
        </Button>
      ))}
      <ErrorText error={error} />
    </span>
  );
}

/** Dernière réponse d'une étape : choisir une valeur crée l'extracteur. */
function Response({
  collectionId,
  automationId,
  step,
  onExtract,
}: {
  collectionId: string;
  automationId: string;
  step?: string;
  onExtract(name: string, extractor: ExtractorDraft): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [response, setResponse] = useState<StepResponse | null>();
  useEffect(() => {
    let live = true;
    if (step) {
      transport
        .automationResponse(collectionId, automationId, step)
        .then((value) => live && setResponse(value))
        .catch(() => live && setResponse(null));
    }
    return () => {
      live = false;
    };
  }, [transport, collectionId, automationId, step]);

  if (!step || response === null) {
    return <Empty illustration="empty-search" text={t("automation-response-empty")} />;
  }
  if (!response) return null;
  let leaves: ReturnType<typeof leavesOf> | undefined;
  try {
    leaves = response.truncated ? undefined : leavesOf(JSON.parse(response.body));
  } catch {
    // Pas du JSON : montré tel quel.
  }
  const row = (
    key: string,
    label: string,
    value: string,
    name: string,
    extractor: ExtractorDraft,
  ) => (
    <li key={key}>
      <button
        type="button"
        className="flex w-full cursor-pointer gap-3 rounded-sm px-2 py-1 text-left hover:bg-bg-hover"
        title={t("automation-extract-add", { name: label })}
        onClick={() => onExtract(name, extractor)}
      >
        <span className="w-2/5 shrink-0 truncate text-fg-muted">{label}</span>
        <span className="min-w-0 flex-1 truncate">{value}</span>
      </button>
    </li>
  );
  return (
    <div data-zone="output" className="flex flex-col gap-3 p-3">
      <p className="text-fg-muted">{t("automation-response-hint")}</p>
      <ul>
        {row("status", t("automation-status"), String(response.status), "code", { from: "status" })}
        {response.headers.map(([name, value], i) =>
          row(`h${i}`, name, value, name, { from: "header", name }),
        )}
      </ul>
      {leaves ? (
        <ul aria-label={t("request-tab-body")}>
          {leaves.map(({ path, key, value }) =>
            row(path, path, value, key, { from: "body", path }),
          )}
        </ul>
      ) : (
        <pre className="break-all whitespace-pre-wrap select-text">{response.body}</pre>
      )}
    </div>
  );
}
