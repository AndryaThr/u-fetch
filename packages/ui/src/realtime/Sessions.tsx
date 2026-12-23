import { useEffect, useState } from "react";
import type { ArchivedSession, Event as RealtimeEvent, SequenceRow } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { DataTable } from "../ui/table";
import { useTask } from "../ui/useTask";

const FORMATS = ["jsonl", "csv", "har"] as const;
const COMPARED = 2_000;

interface Comparison {
  rows: readonly SequenceRow[];
  left: ReadonlyMap<number, RealtimeEvent>;
  right: ReadonlyMap<number, RealtimeEvent>;
}

/** Sessions archivées d'une requête : revoir, rejouer, comparer, exporter. */
export function Sessions({
  collectionId,
  itemId,
  revision,
  onShow,
  onReplay,
}: {
  collectionId: string;
  itemId: string;
  /** Change quand une session s'ouvre ou se ferme : la liste est relue. */
  revision: string;
  onShow(session: ArchivedSession): void;
  onReplay?(session: ArchivedSession): void;
}) {
  const { i18n, language, transport } = useApp();
  const { t } = i18n;
  const [sessions, setSessions] = useState<readonly ArchivedSession[]>([]);
  const [chosen, setChosen] = useState<readonly number[]>([]);
  const [format, setFormat] = useState<string>("jsonl");
  const [comparison, setComparison] = useState<Comparison>();
  const { busy, error, setError, run } = useTask();

  useEffect(() => {
    let live = true;
    transport.realtimeArchive(collectionId, itemId).then(
      (list) => live && setSessions(list),
      (reason) => live && setError(reason),
    );
    return () => {
      live = false;
    };
  }, [transport, collectionId, itemId, revision, setError]);

  const toggle = (id: number) =>
    setChosen((old) => (old.includes(id) ? old.filter((x) => x !== id) : [...old, id].slice(-2)));
  const compare = () =>
    run(async () => {
      const [left, right] = [...chosen].sort((a, b) => a - b) as [number, number];
      const read = async (id: number) => {
        const events = await transport.realtimeEvents(collectionId, id, 0, COMPARED);
        return new Map(events.map((event) => [event.seq, event]));
      };
      const [rows, a, b] = await Promise.all([
        transport.realtimeCompare(collectionId, left, right),
        read(left),
        read(right),
      ]);
      setComparison({ rows, left: a, right: b });
    });

  if (comparison) {
    const cell = (event: RealtimeEvent | undefined, other: boolean, tone: string) => (
      <td className={cn("max-w-0 truncate px-2 py-1 font-editor", !other && tone)}>
        {event && `${event.name ?? event.kind} ${event.text.slice(0, 300)}`}
      </td>
    );
    return (
      <div className="flex flex-col gap-2 p-3">
        <Button className="self-start" onClick={() => setComparison(undefined)}>
          {t("realtime-sessions-back")}
        </Button>
        <DataTable
          className="table-fixed"
          label={t("realtime-sessions-compare")}
          columns={["realtime-session-left", "realtime-session-right"]}
        >
          {comparison.rows.map(({ left, right }, index) => (
            <tr key={index} className="border-b border-border">
              {cell(
                comparison.left.get(left ?? -1),
                right !== null && right !== undefined,
                "bg-diff-removed-bg text-diff-removed",
              )}
              {cell(
                comparison.right.get(right ?? -1),
                left !== null && left !== undefined,
                "bg-diff-added-bg text-diff-added",
              )}
            </tr>
          ))}
        </DataTable>
      </div>
    );
  }
  return (
    <div className="flex flex-col gap-2 p-3">
      <div className="flex flex-wrap items-center gap-2">
        <Button disabled={busy || chosen.length !== 2} onClick={() => void compare()}>
          {t("realtime-sessions-compare")}
        </Button>
        <Select
          aria-label={t("realtime-export-format")}
          value={format}
          onChange={(e) => setFormat(e.target.value)}
        >
          {FORMATS.map((name) => (
            <option key={name} value={name}>
              {name.toUpperCase()}
            </option>
          ))}
        </Select>
        <Button
          disabled={busy || chosen.length !== 1}
          onClick={() => void run(() => transport.realtimeExport(collectionId, chosen[0]!, format))}
        >
          {t("realtime-export")}
        </Button>
      </div>
      <ErrorText error={error} />
      {sessions.length === 0 ? (
        <p className="text-fg-muted">{t("realtime-sessions-empty")}</p>
      ) : (
        <DataTable
          label={t("realtime-tab-sessions")}
          columns={[
            "realtime-session-select-column",
            "realtime-session-date",
            "realtime-session-messages",
            "realtime-session-state",
            "realtime-session-actions",
          ]}
        >
          {sessions.map((session) => {
            const id = session.id ?? 0;
            const date = new Date(session.startedAt ?? 0).toLocaleString(language);
            return (
              <tr key={id} className="border-b border-border">
                <td className="px-2">
                  <input
                    type="checkbox"
                    aria-label={t("realtime-session-select", { date })}
                    checked={chosen.includes(id)}
                    onChange={() => toggle(id)}
                  />
                </td>
                <td className="px-2" title={session.url}>
                  {date}
                </td>
                <td className="px-2">
                  {t("realtime-totals", { sent: session.sent, received: session.received })}
                </td>
                <td className="px-2">{t(`realtime-state-${session.state}`)}</td>
                <td className="px-2 text-right whitespace-nowrap">
                  <Button variant="ghost" onClick={() => onShow(session)}>
                    {t("realtime-session-show")}
                  </Button>
                  {onReplay && (
                    <Button variant="ghost" onClick={() => onReplay(session)}>
                      {t("realtime-session-replay")}
                    </Button>
                  )}
                </td>
              </tr>
            );
          })}
        </DataTable>
      )}
    </div>
  );
}
