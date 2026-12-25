import { useEffect, useState, type ReactNode } from "react";
import type {
  CoreError,
  JsonValue,
  LoadBatch,
  LoadComparison,
  LoadReport,
  LoadSample,
  LoadState,
  RequestReport,
} from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Input, Select, Textarea } from "../ui/field";
import { ConfirmDialog, ErrorText } from "../ui/notice";
import { DataTable } from "../ui/table";
import { useTask } from "../ui/useTask";
import { LoadChart } from "./LoadChart";
import { ALL, emptyForm, scenarios, toDraft, toForm, type LoadForm } from "./model";

const section =
  "flex flex-col gap-2 border-b border-border py-3 first:pt-0 last:border-b-0 last:pb-0";
/** Écart accepté entre deux rapports avant de parler de régression. */
const TOLERANCE = 0.1;
const LIMITS = ["maxErrorRate", "maxP50Ms", "maxP90Ms", "maxP99Ms", "minRps"] as const;
/** Marque remplacée par un identifiant unique dans chaque message envoyé. */
const MESSAGE_PLACEHOLDER = '{"id":"{{loadId}}"}';

/** Test en cours : totaux du dernier lot et points déjà reçus. */
interface Live {
  batch?: LoadBatch;
  timeline: readonly LoadSample[];
}

/** Nombre du cœur ; `null` : il n'était pas fini. */
type Measured = number | null;

/** Mise en forme des mesures dans la langue de l'interface. */
function useMeasures() {
  const { i18n, language } = useApp();
  const whole = new Intl.NumberFormat(language, { maximumFractionDigits: 0 });
  const fine = new Intl.NumberFormat(language, { maximumFractionDigits: 2 });
  const percent = new Intl.NumberFormat(language, {
    style: "percent",
    maximumFractionDigits: 2,
  });
  const signed = new Intl.NumberFormat(language, {
    style: "percent",
    maximumFractionDigits: 1,
    signDisplay: "exceptZero",
  });
  const measure = (metric: string, measured: Measured) => {
    const value = measured ?? 0;
    if (metric === "errorRate") return percent.format(value);
    if (metric === "rps") return `${whole.format(value)}/s`;
    return `${fine.format(value)} ms`;
  };
  return {
    whole: (value: Measured) => whole.format(value ?? 0),
    signed: (value: number) => signed.format(value),
    seconds: (ms: Measured) => `${fine.format(Math.round((ms ?? 0) / 100) / 10)} s`,
    measure,
    name: (metric: string) => i18n.t(`load-metric-${metric}`),
    /** Statut HTTP, nom d'un test, ou erreur traduite. */
    failure: (kind: string) => {
      if (/^\d+$/.test(kind)) return `HTTP ${kind}`;
      if (kind.startsWith("test:")) return kind.slice("test:".length);
      return i18n.error({ code: kind, args: {} });
    },
  };
}

function Tiles({ items }: { items: readonly (readonly [metric: string, value: string])[] }) {
  const { t } = useApp().i18n;
  return (
    <dl className="grid grid-cols-[repeat(auto-fit,minmax(7.5rem,1fr))] gap-2">
      {items.map(([metric, value]) => (
        <div key={metric} className="rounded-md border border-border px-2.5 py-1.5">
          <dt className="text-fg-muted">{t(`load-metric-${metric}`)}</dt>
          <dd className="text-[1.15em] font-semibold">{value}</dd>
        </div>
      ))}
    </dl>
  );
}

/** Chiffres, courbes, requêtes et échecs, en direct ou d'un rapport. */
function Results({
  total,
  extra,
  timeline,
  requests,
  failures,
}: {
  total: RequestReport;
  extra: readonly (readonly [string, string])[];
  timeline: readonly LoadSample[];
  requests: readonly RequestReport[];
  failures: LoadReport["failures"];
}) {
  const { t } = useApp().i18n;
  const { measure, name, whole, seconds, failure } = useMeasures();
  const rate = total.requests ? (total.errors ?? 0) / total.requests : 0;
  const { latency } = total;
  const at = timeline.map((sample) => sample.at ?? 0);
  const kinds = Object.entries(failures);
  return (
    <>
      <Tiles
        items={[
          ["requests", whole(total.requests)],
          ["rps", measure("rps", total.rps)],
          ["errorRate", measure("errorRate", rate)],
          ["p50", measure("p50", latency.p50)],
          ["p99", measure("p99", latency.p99)],
          ...extra,
        ]}
      />
      {timeline.length > 1 && (
        <>
          <LoadChart
            title={name("rps")}
            at={at}
            seconds={seconds}
            format={(value) => measure("rps", value)}
            series={[
              {
                name: name("rps"),
                stroke: "stroke-graph-1",
                dot: "bg-graph-1",
                values: timeline.map((sample) => sample.rps ?? 0),
              },
            ]}
          />
          <LoadChart
            title={t("load-latency")}
            at={at}
            seconds={seconds}
            format={(value) => measure("p50", value)}
            series={[
              {
                name: name("p50"),
                stroke: "stroke-graph-1",
                dot: "bg-graph-1",
                values: timeline.map((sample) => sample.p50 ?? 0),
              },
              {
                name: name("p99"),
                stroke: "stroke-graph-3",
                dot: "bg-graph-3",
                values: timeline.map((sample) => sample.p99 ?? 0),
              },
            ]}
          />
        </>
      )}
      {requests.length > 0 && (
        <DataTable
          label={t("load-requests")}
          columns={[
            "load-request",
            "load-metric-requests",
            "load-metric-errors",
            "load-metric-rps",
            "load-metric-p50",
            "load-metric-p90",
            "load-metric-p99",
            "load-metric-max",
          ]}
        >
          {requests.map((request, index) => (
            <tr key={index} className="border-b border-border tabular-nums">
              <td className="p-2">{request.name}</td>
              <td className="p-2">{whole(request.requests)}</td>
              <td className={cn("p-2", (request.errors ?? 0) > 0 && "text-danger")}>
                {whole(request.errors)}
              </td>
              <td className="p-2">{whole(request.rps)}</td>
              {(["p50", "p90", "p99", "max"] as const).map((key) => (
                <td key={key} className="p-2 whitespace-nowrap">
                  {measure(key, request.latency[key])}
                </td>
              ))}
            </tr>
          ))}
        </DataTable>
      )}
      {kinds.length > 0 && (
        <div>
          <h3 className="font-semibold">{t("load-failures")}</h3>
          <ul>
            {kinds.map(([kind, count]) => (
              <li key={kind} className="text-danger">
                {failure(kind)} × {whole(count)}
              </li>
            ))}
          </ul>
        </div>
      )}
    </>
  );
}

function Report({ report }: { report: LoadReport }) {
  const { t } = useApp().i18n;
  const { measure, name, whole, seconds } = useMeasures();
  const { realtime } = report;
  const extra: (readonly [string, string])[] = [
    ["duration", seconds(report.duration)],
    ["vus", whole(report.vus)],
  ];
  if ((report.dropped ?? 0) > 0) extra.push(["dropped", whole(report.dropped)]);
  if (realtime) {
    extra.push(
      ["connections", whole(realtime.connections)],
      ["messages", measure("rps", realtime.messageRate)],
      ["disconnections", measure("errorRate", realtime.disconnectionRate)],
    );
  }
  return (
    <>
      {report.stopped && <p className="text-warning">{t("load-stopped")}</p>}
      {report.breaches.length === 0 && !report.stopped && (
        <p className="text-success">{t("load-passed")}</p>
      )}
      {report.breaches.map((breach) => (
        <p key={breach.metric} className="text-danger">
          {t("load-breach", {
            metric: name(breach.metric),
            value: measure(breach.metric, breach.value),
            limit: measure(breach.metric, breach.limit),
          })}
        </p>
      ))}
      <Results
        total={report.total}
        extra={extra}
        timeline={report.timeline}
        requests={report.requests}
        failures={report.failures}
      />
    </>
  );
}

function Comparison({ comparison }: { comparison: LoadComparison }) {
  const { t } = useApp().i18n;
  const { measure, name, signed } = useMeasures();
  return (
    <div>
      <p className={comparison.regressions > 0 ? "text-danger" : "text-success"}>
        {t("load-regressions", { count: comparison.regressions })}
      </p>
      <DataTable
        label={t("load-comparison")}
        columns={["load-metric-column", "load-before", "load-after", "load-change"]}
      >
        {comparison.rows.map((row) => (
          <tr
            key={`${row.request ?? ""}/${row.metric}`}
            className="border-b border-border tabular-nums"
          >
            <td className="p-2">
              {row.request ? `${row.request} · ${name(row.metric)}` : name(row.metric)}
            </td>
            <td className="p-2">{measure(row.metric, row.before)}</td>
            <td className="p-2">{measure(row.metric, row.after)}</td>
            <td className={cn("p-2", row.regression && "font-semibold text-danger")}>
              {row.change == null ? "—" : signed(row.change)}
              {row.regression && ` ${t("load-regression")}`}
            </td>
          </tr>
        ))}
      </DataTable>
    </div>
  );
}

/**
 * Test de charge (plan 62) : réglages, avancement en direct, rapports gardés,
 * comparaison de deux versions et exports.
 */
export default function LoadDialog({
  collectionId,
  onClose,
}: {
  collectionId: string;
  onClose(): void;
}) {
  const { i18n, transport, trees, language } = useApp();
  const { t } = i18n;
  const { whole } = useMeasures();
  const entries = useSignal(trees.get(collectionId).entries);
  const { busy, error, setError, run } = useTask();
  const [state, setState] = useState<LoadState>({ saved: [], past: [] });
  const [path, setPath] = useState("");
  const [form, setForm] = useState<LoadForm>(() => emptyForm(t("load-new-name")));
  const [label, setLabel] = useState("");
  const [runId, setRunId] = useState<string>();
  const [live, setLive] = useState<Live>();
  const [shown, setShown] = useState("");
  const [before, setBefore] = useState("");
  const [found, setFound] = useState<{ of: string; comparison: LoadComparison }>();
  const [status, setStatus] = useState("");
  const [removing, setRemoving] = useState(false);

  const refresh = async () => setState(await transport.loadState(collectionId));
  useEffect(() => {
    transport.loadState(collectionId).then(setState, setError);
  }, [transport, collectionId, setError]);

  const report = state.past.find((one) => one.id === shown);
  const others = state.past.filter((one) => one.id !== shown);
  const compared = others.some((one) => one.id === before) ? before : "";
  useEffect(() => {
    if (!compared || !shown) return;
    let current = true;
    transport
      .loadCompare(collectionId, compared, shown, TOLERANCE)
      .then((comparison) => current && setFound({ of: `${compared}/${shown}`, comparison }))
      .catch((reason: CoreError) => current && setError(reason));
    return () => {
      current = false;
    };
  }, [transport, collectionId, compared, shown, setError]);

  // Le temps d'un nouveau calcul, l'ancienne comparaison ne s'affiche pas.
  const comparison = found?.of === `${compared}/${shown}` ? found.comparison : undefined;

  const known = state.saved.find((one) => one.path === path)?.draft;
  const draft = (): JsonValue => toDraft(form, known);
  const change = (patch: Partial<LoadForm>) => {
    setForm({ ...form, ...patch });
  };
  const open = (next: string) => {
    const saved = state.saved.find((one) => one.path === next);
    setPath(next);
    setForm(saved ? toForm(saved.draft) : emptyForm(t("load-new-name")));
    setStatus("");
  };

  const start = () => {
    setStatus("");
    setError(undefined);
    setRunId(undefined);
    setShown("");
    setLive({ timeline: [] });
    transport
      .loadStart(collectionId, draft(), label.trim() || null, (event) => {
        if (event.event === "progress") {
          const { batch } = event;
          setLive((last) => ({
            batch,
            timeline: batch.sample
              ? [...(last?.timeline ?? []), batch.sample]
              : (last?.timeline ?? []),
          }));
          return;
        }
        setLive(undefined);
        if (event.event === "failed") {
          setError(event.error);
          return;
        }
        const done = event.report;
        setState((last) => ({
          ...last,
          past: [done, ...last.past.filter((one) => one.id !== done.id)],
        }));
        setShown(done.id);
      })
      .then(setRunId)
      .catch((reason: CoreError) => {
        setError(reason);
        setLive(undefined);
      });
  };
  const save = () =>
    run(async () => {
      const saved = await transport.loadSave(collectionId, path || null, draft());
      await refresh();
      setPath(saved);
      setStatus(t("load-saved", { path: saved }));
    });
  const write = (name: string, text: () => Promise<string>) =>
    run(async () => {
      if (await transport.saveText(name, await text())) setStatus(t("load-exported"));
    });

  const running = live !== undefined;
  const groups = scenarios(entries);
  const all = [...groups.folders, ...groups.requests, ...groups.automations];
  // Un fichier peut désigner son scénario par son chemin.
  const target = all.find((one) => one.id === form.scenario || one.path === form.scenario);
  const dates = new Intl.DateTimeFormat(language, { dateStyle: "short", timeStyle: "medium" });
  const title = (one: LoadReport) =>
    [dates.format(one.startedAt ?? 0), one.name, one.label].filter(Boolean).join(" · ");
  const number = (key: "vus" | "rate" | "duration" | "iterations" | (typeof LIMITS)[number]) => (
    <Input
      type="number"
      min={0}
      step="any"
      value={form[key]}
      onChange={(e) => change({ [key]: e.target.value })}
    />
  );
  const group = (key: string, items: typeof all): ReactNode =>
    items.length > 0 && (
      <optgroup label={t(key)}>
        {items.map((one) => (
          <option key={one.id} value={one.id}>
            {one.name}
          </option>
        ))}
      </optgroup>
    );
  const pick = (key: string, value: string, set: (value: string) => void, items: LoadReport[]) => (
    <label className="flex min-w-0 items-center gap-2">
      <span>{t(key)}</span>
      <Select className="max-w-72" value={value} onChange={(e) => set(e.target.value)}>
        <option value="">{t("load-none")}</option>
        {items.map((one) => (
          <option key={one.id} value={one.id}>
            {title(one)}
          </option>
        ))}
      </Select>
    </label>
  );

  return (
    <Dialog
      title={t("load-title")}
      className="top-[6vh] h-[86vh] max-h-[86vh] w-[min(1120px,94vw)]"
      onClose={() => {
        // Un test s'arrête par son bouton, pas en fermant par mégarde.
        if (!running) onClose();
      }}
    >
      <div className="flex min-h-0 flex-1 gap-3">
        <fieldset
          disabled={running}
          className="flex w-88 shrink-0 flex-col overflow-auto border-r border-border pr-3"
        >
          <section className={section}>
            <Field label={t("load-test")}>
              <Select value={path} onChange={(e) => open(e.target.value)}>
                <option value="">{t("load-new")}</option>
                {state.saved.map((one) => (
                  <option key={one.path} value={one.path}>
                    {toForm(one.draft).name}
                  </option>
                ))}
              </Select>
            </Field>
            <Field label={t("load-name")}>
              <Input value={form.name} onChange={(e) => change({ name: e.target.value })} />
            </Field>
            <Field label={t("load-scenario")}>
              <Select
                value={target?.id ?? form.scenario}
                onChange={(e) => change({ scenario: e.target.value })}
              >
                <option value={ALL}>{t("load-whole-collection")}</option>
                {!target && form.scenario !== ALL && (
                  <option value={form.scenario}>{form.scenario}</option>
                )}
                {group("load-folders", groups.folders)}
                {group("load-single-requests", groups.requests)}
                {group("load-automations", groups.automations)}
              </Select>
            </Field>
            {target?.kind === "ws" && (
              <label className="flex flex-col gap-1">
                <span>{t("load-message")}</span>
                <Textarea
                  rows={3}
                  placeholder={MESSAGE_PLACEHOLDER}
                  value={form.message}
                  onChange={(e) => change({ message: e.target.value })}
                />
                <span className="text-fg-muted">{t("load-message-hint")}</span>
              </label>
            )}
          </section>
          <section className={section}>
            <Field label={t("load-pace")}>
              <Select
                value={form.pace}
                onChange={(e) => change({ pace: e.target.value as LoadForm["pace"] })}
              >
                <option value="users">{t("load-pace-users")}</option>
                <option value="rate">{t("load-pace-rate")}</option>
              </Select>
            </Field>
            {form.pace === "rate" && <Field label={t("load-rate")}>{number("rate")}</Field>}
            <Field label={t(form.pace === "rate" ? "load-max-users" : "load-metric-vus")}>
              {number("vus")}
            </Field>
            <Field label={t("load-length")}>
              <Select
                value={form.length}
                onChange={(e) => change({ length: e.target.value as LoadForm["length"] })}
              >
                {(["duration", "iterations", "stages"] as const).map((length) => (
                  <option key={length} value={length}>
                    {t(`load-length-${length}`)}
                  </option>
                ))}
              </Select>
            </Field>
            {form.length === "duration" && (
              <Field label={t("load-seconds")}>{number("duration")}</Field>
            )}
            {form.length === "iterations" && (
              <Field label={t("load-iterations")}>{number("iterations")}</Field>
            )}
            {form.length === "stages" && (
              <>
                <p className="text-fg-muted">{t(`load-stages-hint-${form.pace}`)}</p>
                <div aria-hidden className="flex gap-1 pr-9 text-fg-muted">
                  <span className="flex-1">{t("load-stage-seconds-short")}</span>
                  <span className="flex-1">{t("load-stage-target-short")}</span>
                </div>
                {form.stages.map((stage, index) => {
                  const set = (patch: Partial<typeof stage>) =>
                    change({
                      stages: form.stages.map((one, i) =>
                        i === index ? { ...one, ...patch } : one,
                      ),
                    });
                  const input = (key: keyof typeof stage, text: string) => (
                    <Input
                      type="number"
                      min={0}
                      step="any"
                      className="flex-1"
                      aria-label={t(text, { rank: index + 1 })}
                      value={stage[key]}
                      onChange={(e) => set({ [key]: e.target.value })}
                    />
                  );
                  return (
                    <div key={index} className="flex items-center gap-1">
                      {input("duration", "load-stage-seconds")}
                      {input("target", "load-stage-target")}
                      <Button
                        variant="ghost"
                        size="icon"
                        disabled={form.stages.length === 1}
                        aria-label={t("load-stage-remove", { rank: index + 1 })}
                        onClick={() =>
                          change({ stages: form.stages.filter((_, i) => i !== index) })
                        }
                      >
                        <Icon name="action.close" />
                      </Button>
                    </div>
                  );
                })}
                <Button
                  onClick={() =>
                    change({ stages: [...form.stages, { duration: "10", target: "0" }] })
                  }
                >
                  {t("load-stage-add")}
                </Button>
              </>
            )}
          </section>
          <section className={section}>
            <h3 className="font-semibold">{t("load-limits")}</h3>
            <p className="text-fg-muted">{t("load-limits-hint")}</p>
            {LIMITS.map((limit) => (
              <Field key={limit} label={t(`load-limit-${limit}`)}>
                {number(limit)}
              </Field>
            ))}
          </section>
          <section className={section}>
            <Field label={t("load-label")}>
              <Input value={label} onChange={(e) => setLabel(e.target.value)} />
            </Field>
            <div className="flex flex-wrap gap-2">
              <Button disabled={busy || form.name.trim() === ""} onClick={() => void save()}>
                {t("load-save")}
              </Button>
              <Button
                disabled={busy}
                onClick={() => void write("load.js", () => transport.loadK6(collectionId, draft()))}
              >
                {t("load-k6")}
              </Button>
              {path && (
                <Button variant="ghost" disabled={busy} onClick={() => setRemoving(true)}>
                  {t("load-delete")}
                </Button>
              )}
            </div>
          </section>
        </fieldset>
        <section className="flex min-w-0 flex-1 flex-col gap-3 overflow-auto pr-1">
          <div className="flex flex-wrap items-center gap-3">
            {running ? (
              <Button
                disabled={!runId}
                onClick={() => {
                  if (runId) transport.runCancel(runId).catch(setError);
                }}
              >
                {t("load-stop")}
              </Button>
            ) : (
              <Button variant="primary" disabled={busy} onClick={start}>
                {t("load-start")}
              </Button>
            )}
            {!running && state.past.length > 0 && (
              <>
                {pick("load-report", shown, setShown, state.past)}
                {report && others.length > 0 && pick("load-compare", compared, setBefore, others)}
              </>
            )}
          </div>
          <p role="status" className="text-fg-muted empty:hidden">
            {running ? t("load-running", { count: live.batch?.active ?? 0 }) : status}
          </p>
          <ErrorText error={error} />
          {live?.batch && (
            <Results
              total={live.batch.total}
              extra={[["vus", whole(live.batch.active)]]}
              timeline={live.timeline}
              requests={[]}
              failures={live.batch.failures}
            />
          )}
          {!running && !report && <p className="text-fg-muted">{t("load-intro")}</p>}
          {!running && report && (
            <>
              <div className="flex items-center gap-1">
                <h3 className="min-w-0 flex-1 truncate font-semibold">{title(report)}</h3>
                {(["html", "json"] as const).map((format) => (
                  <Button
                    key={format}
                    variant="ghost"
                    disabled={busy}
                    onClick={() =>
                      void write(`load.${format}`, () =>
                        transport.loadExport(collectionId, report.id, format),
                      )
                    }
                  >
                    {t(`load-export-${format}`)}
                  </Button>
                ))}
              </div>
              {comparison && <Comparison comparison={comparison} />}
              <Report report={report} />
            </>
          )}
        </section>
      </div>
      <DialogActions>
        <Button disabled={running} onClick={onClose}>
          {t("diagnostics-close")}
        </Button>
      </DialogActions>
      {removing && (
        <ConfirmDialog
          title={t("load-delete")}
          confirm={t("load-delete")}
          onClose={() => setRemoving(false)}
          onConfirm={() =>
            void run(async () => {
              await transport.loadDelete(collectionId, path);
              open("");
              await refresh();
            })
          }
        >
          {t("load-delete-confirm", { path })}
        </ConfirmDialog>
      )}
    </Dialog>
  );
}
