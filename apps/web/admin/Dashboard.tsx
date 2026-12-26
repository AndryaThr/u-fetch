import { LoadChart, type Series } from "@u-fetch/ui/load/LoadChart";
import { Button } from "@u-fetch/ui/ui/button";
import { Input } from "@u-fetch/ui/ui/field";
import { useState } from "react";
import type { Share, Totals } from "./api";
import { dateOf, dayOf, today, useAdmin, useData, useFormats } from "./context";
import { Card, Labelled, Pager, Refusal, Table } from "./parts";

const PERIODS = [7, 30, 90, 365];
const FIRST = { stroke: "stroke-graph-1", dot: "bg-graph-1" };
const SECOND = { stroke: "stroke-graph-3", dot: "bg-graph-3" };
const TOTALS = ["views", "visitors", "downloads", "openApp", "feedback"] as const;
/** Répartitions du site, puis des téléchargements ; la clé est un mot du serveur. */
const SPLITS = [
  "page",
  "referrer",
  "language",
  "browser",
  "system",
  "download-version",
  "download-system",
  "download-kind",
];

export function Dashboard() {
  const { api, i18n, query, go } = useAdmin();
  const { t } = i18n;
  const { number, day: dayText } = useFormats();
  const valid = (text: string | null) =>
    text && /^\d{4}-\d\d-\d\d$/.test(text) ? text : undefined;
  const to = dayOf(valid(query.get("to")) ?? dateOf(today()));
  const from = Math.min(to, dayOf(valid(query.get("from")) ?? dateOf(to - 29)));
  const { data, error } = useData(`${from}-${to}`, async () => ({
    ...(await api.dashboard(from, to)),
    // Les données gardent leur période : une autre peut être déjà demandée.
    dates: Array.from({ length: to - from + 1 }, (_, index) => from + index),
  }));
  const choose = (start: number, end: number) =>
    go({ from: dateOf(start), to: dateOf(end) }, { replace: true });

  // Le graphique mesure en millisecondes ; un point par jour.
  const ms = (list: readonly number[]) => list.map((one) => one * 86_400_000);
  const day = (value: number) => dayText(value / 86_400_000);
  const chart = (title: string, at: readonly number[], series: Series[]) => (
    <Card title={title}>
      <LoadChart
        title={title}
        hideTitle
        at={ms(at)}
        series={series}
        format={number}
        seconds={day}
      />
      <details>
        <summary className="cursor-pointer text-fg-muted">{t("admin-table")}</summary>
        <div className="mt-2 max-h-72 overflow-y-auto">
          <Table
            label={title}
            numbers={series.map((_, index) => index + 1)}
            columns={[t("admin-date"), ...series.map(({ name }) => name)]}
          >
            {at.map((one, index) => (
              <tr key={one} className="border-b border-border">
                <th scope="row" className="px-2 py-1 text-left font-normal whitespace-nowrap">
                  {dayText(one)}
                </th>
                {series.map(({ name, values }) => (
                  <td key={name} className="px-2 py-1 text-right tabular-nums">
                    {number(values[index] ?? 0)}
                  </td>
                ))}
              </tr>
            ))}
          </Table>
        </div>
      </details>
    </Card>
  );

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-end gap-3">
        <div role="group" aria-label={t("admin-period")} className="flex flex-wrap gap-1.5">
          {PERIODS.map((length) => (
            <Button
              key={length}
              aria-pressed={to === today() && to - from + 1 === length}
              className="aria-pressed:border-accent aria-pressed:bg-bg-selected"
              onClick={() => choose(today() - length + 1, today())}
            >
              {t("admin-days", { count: length })}
            </Button>
          ))}
        </div>
        <Labelled label={t("admin-from")}>
          {(id) => (
            <Input
              id={id}
              type="date"
              max={dateOf(to)}
              value={dateOf(from)}
              onChange={(e) => e.target.value && choose(dayOf(e.target.value), to)}
            />
          )}
        </Labelled>
        <Labelled label={t("admin-to")}>
          {(id) => (
            <Input
              id={id}
              type="date"
              min={dateOf(from)}
              value={dateOf(to)}
              onChange={(e) => e.target.value && choose(from, dayOf(e.target.value))}
            />
          )}
        </Labelled>
      </div>
      <Refusal error={error} />
      {data && (
        <>
          <dl className="grid grid-cols-[repeat(auto-fit,minmax(150px,1fr))] gap-3">
            {TOTALS.map((name) => (
              <Total key={name} name={name} current={data.current} previous={data.previous} />
            ))}
          </dl>
          <p className="text-fg-muted">{t("admin-estimates")}</p>
          <div className="grid gap-4 lg:grid-cols-2">
            {chart(t("admin-visits"), data.dates, [
              { ...FIRST, name: t("admin-total-views"), values: data.days.views },
              { ...SECOND, name: t("admin-total-visitors"), values: data.days.visitors },
            ])}
            {chart(t("admin-total-downloads"), data.dates, [
              { ...FIRST, name: t("admin-total-downloads"), values: data.days.downloads },
            ])}
            {chart(
              t("admin-weekly"),
              data.weeks.map(([start]) => start),
              [
                {
                  ...FIRST,
                  name: t("admin-total-feedback"),
                  values: data.weeks.map(([, count]) => count),
                },
              ],
            )}
            <Split
              name="feedback-kind"
              rows={data.splits["feedback-kind"]!}
              word="feedback-kind-"
            />
            <Split
              name="feedback-status"
              rows={data.splits["feedback-status"]!}
              word="admin-status-"
            />
            {SPLITS.map((name) => (
              <Split key={name} name={name} rows={data.splits[name]!} />
            ))}
          </div>
          <DownloadList from={from} to={to} />
        </>
      )}
    </div>
  );
}

function Total({
  name,
  current,
  previous,
}: {
  name: keyof Totals;
  current: Totals;
  previous: Totals;
}) {
  const { t } = useAdmin().i18n;
  const { number } = useFormats();
  const [now, before] = [current[name], previous[name]];
  const change = before === 0 ? undefined : Math.round(((now - before) / before) * 100);
  return (
    <div className="flex flex-col rounded-md border border-border bg-bg p-3">
      <dt className="text-fg-muted">{t(`admin-total-${name}`)}</dt>
      <dd className="text-[1.7em] font-semibold">{number(now)}</dd>
      <dd className="text-fg-muted">
        {t("admin-before", { count: number(before) })}
        {change !== undefined && ` (${change > 0 ? "+" : ""}${number(change)} %)`}
      </dd>
    </div>
  );
}

/** Répartition : un tableau dont chaque ligne porte sa barre. */
function Split({ name, rows, word }: { name: string; rows: readonly Share[]; word?: string }) {
  const { t } = useAdmin().i18n;
  const { number } = useFormats();
  const top = Math.max(1, ...rows.map(({ count }) => count));
  const title = t(`admin-split-${name}`);
  return (
    <Card title={title}>
      {rows.length === 0 ? (
        <p className="text-fg-muted">{t("admin-nothing")}</p>
      ) : (
        <table aria-label={title} className="w-full">
          <tbody>
            {rows.map(({ key, count }) => (
              <tr key={key}>
                <th scope="row" className="w-1/3 py-1 pr-3 text-left font-normal break-all">
                  {word ? t(word + key) : key === "other" ? t("admin-other") : key}
                </th>
                <td aria-hidden="true" className="py-1">
                  {count > 0 && (
                    <div
                      className="h-3 min-w-0.5 rounded-r-sm bg-graph-1"
                      style={{ width: `${(count / top) * 100}%` }}
                    />
                  )}
                </td>
                <td className="w-px py-1 pl-3 text-right tabular-nums">{number(count)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </Card>
  );
}

function DownloadList({ from, to }: { from: number; to: number }) {
  const { api, i18n } = useAdmin();
  const { t } = i18n;
  const { time } = useFormats();
  const [at, setAt] = useState({ key: "", page: 0 });
  // Une autre période repart de sa première page.
  const page = at.key === `${from}-${to}` ? at.page : 0;
  const { data, error } = useData(`${from}-${to}-${page}`, () => api.downloads(from, to, page));
  const title = t("admin-each-download");
  return (
    <Card title={title}>
      <Refusal error={error} />
      {data?.total === 0 && <p className="text-fg-muted">{t("admin-nothing")}</p>}
      {data && data.total > 0 && (
        <>
          <Table
            label={title}
            columns={["date", "file", "version", "system", "package"].map((name) =>
              t(`admin-${name}`),
            )}
          >
            {data.items.map((item, index) => (
              <tr key={index} className="border-b border-border">
                {[time(item.at), item.file, item.version, item.system, item.kind].map(
                  (text, column) => (
                    <td key={column} className="px-2 py-1 whitespace-nowrap">
                      {text}
                    </td>
                  ),
                )}
              </tr>
            ))}
          </Table>
          <Pager
            page={page}
            size={data.pageSize}
            total={data.total}
            onPage={(next) => setAt({ key: `${from}-${to}`, page: next })}
          />
        </>
      )}
    </Card>
  );
}
