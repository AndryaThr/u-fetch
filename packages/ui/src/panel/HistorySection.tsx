import { useCallback, useEffect, useState, type ReactNode } from "react";
import type { Change, HistoryDetail, HistoryRow, ResponseRef } from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { formatMs, formatSize, statusColor } from "../request/response";
import { ResponseDiffDialog } from "../request/ResponseDiffDialog";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { ErrorText } from "../ui/notice";
import { Block } from "./Block";
import { useAnswer, useKept } from "./hooks";
import { Trend } from "./Trend";

const SHOWN = 30;
const MAX_CHANGES = 100;
const COLOR = { added: "text-success", removed: "text-danger", modified: "text-warning" };
const saved = (id: number): ResponseRef => ({ kind: "history", id });

/** Derniers envois d'une requête, ou de toute la collection (`itemId` absent). */
export function HistorySection({
  collectionId,
  itemId,
}: {
  collectionId: string;
  itemId?: string;
}) {
  const { i18n, transport, language, runs, navigation } = useApp();
  const { t } = i18n;
  const phase = useSignal(runs.get(collectionId, itemId ?? "").state).response.phase;
  const [round, setRound] = useState(0);
  // Le cœur écrit l'envoi dans l'historique juste après l'avoir terminé.
  useEffect(() => {
    if (phase === "idle" || phase === "sending") return;
    const timer = setTimeout(() => setRound((n) => n + 1), 300);
    return () => clearTimeout(timer);
  }, [phase]);
  const { value: rows, error } = useAnswer(
    useCallback(
      () => transport.historyQuery(collectionId, { item: itemId, offset: 0, limit: SHOWN }),
      // oxlint-disable-next-line react-hooks/exhaustive-deps
      [transport, collectionId, itemId, round],
    ),
  );
  const [pinnedId, pin] = useKept<number>(`pinned:${collectionId}:${itemId ?? ""}`);
  const [opened, setOpened] = useState<number>();
  const [chosen, setChosen] = useState<readonly number[]>([]);
  const [comparing, setComparing] = useState(false);

  if (!rows) return <ErrorText error={error} className="p-3" />;
  const known = rows.filter((row): row is HistoryRow & { id: number } => row.id !== null);
  const latest = known.find((row) => row.id !== pinnedId);
  const when = (row: HistoryRow) =>
    row.sentAt ? new Date(row.sentAt).toLocaleString(language) : "—";
  return (
    <>
      <ErrorText error={error} className="p-3" />
      {itemId && pinnedId !== undefined && (
        <Pinned
          key={pinnedId}
          collectionId={collectionId}
          itemId={itemId}
          id={pinnedId}
          latest={latest?.id}
          onUnpin={() => pin(undefined)}
        />
      )}
      {itemId && known.length > 1 && (
        <Block title={t("panel-trend")}>
          <Trend rows={[...known].reverse()} />
        </Block>
      )}
      <Block
        title={t("panel-history-recent")}
        action={
          <Button
            variant="ghost"
            disabled={chosen.length !== 2}
            title={t("panel-history-compare-hint")}
            onClick={() => setComparing(true)}
          >
            {t("panel-history-compare")}
          </Button>
        }
      >
        {known.length === 0 && <p className="text-fg-muted">{t("panel-history-empty")}</p>}
        <ul className="flex flex-col">
          {known.map((row) => (
            <li key={row.id} className="flex flex-col">
              <div className="flex items-center gap-2">
                <input
                  type="checkbox"
                  aria-label={t("panel-history-choose", { date: when(row) })}
                  checked={chosen.includes(row.id)}
                  // Deux envois au plus : le troisième remplace le plus ancien choisi.
                  onChange={(e) =>
                    setChosen((ids) =>
                      e.target.checked
                        ? [...ids, row.id].slice(-2)
                        : ids.filter((id) => id !== row.id),
                    )
                  }
                />
                <button
                  type="button"
                  aria-expanded={opened === row.id}
                  className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 rounded-sm px-1 py-1.5 text-left hover:bg-bg-hover"
                  onClick={() => setOpened(opened === row.id ? undefined : row.id)}
                >
                  <Status row={row} />
                  {!itemId && <span className="min-w-0 truncate">{row.url}</span>}
                  <span className="shrink-0">{formatMs(row.durationMs ?? 0, language)}</span>
                  <span className="ml-auto truncate text-fg-muted">{when(row)}</span>
                </button>
              </div>
              {opened === row.id && (
                <Response collectionId={collectionId} id={row.id}>
                  {itemId && row.id !== pinnedId && (
                    <Button onClick={() => pin(row.id)}>{t("panel-pin")}</Button>
                  )}
                  {!itemId && row.itemId && (
                    <Button onClick={() => navigation.openItem(collectionId, row.itemId)}>
                      {t("panel-open-item")}
                    </Button>
                  )}
                </Response>
              )}
            </li>
          ))}
        </ul>
      </Block>
      {comparing && chosen.length === 2 && (
        <ResponseDiffDialog
          collectionId={collectionId}
          itemId={itemId}
          // Du plus ancien au plus récent.
          initialA={saved(Math.min(...chosen))}
          initialB={saved(Math.max(...chosen))}
          onClose={() => setComparing(false)}
        />
      )}
    </>
  );
}

function Status({ row }: { row: HistoryRow }) {
  const { t } = useApp().i18n;
  return row.status == null ? (
    <span className="shrink-0 font-semibold text-danger">{t("panel-history-failed")}</span>
  ) : (
    <span className="shrink-0 font-semibold" style={{ color: statusColor(row.status) }}>
      {row.status}
    </span>
  );
}

/** Réponse gardée dans l'historique. */
function Response({
  collectionId,
  id,
  children,
}: {
  collectionId: string;
  id: number;
  children?: ReactNode;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { value: detail, error } = useAnswer<HistoryDetail | null>(
    useCallback(() => transport.historyGet(collectionId, id), [transport, collectionId, id]),
  );
  return (
    <div className="flex flex-col gap-2 pb-2">
      <ErrorText error={error} />
      {detail === null && <p className="text-fg-muted">{t("panel-history-gone")}</p>}
      {detail && <Body text={detail.responseBody} />}
      <div className="flex gap-2 empty:hidden">{children}</div>
    </div>
  );
}

function Body({ text }: { text?: string | null }) {
  const { t } = useApp().i18n;
  if (typeof text !== "string")
    return <p className="text-fg-muted">{t("history-body-not-saved")}</p>;
  return (
    <pre
      tabIndex={0}
      aria-label={t("history-response")}
      data-zone="output"
      className="max-h-72 overflow-auto rounded-md border border-border bg-bg p-2 font-output whitespace-pre-wrap select-text"
    >
      {text}
    </pre>
  );
}

/** Réponse de référence, et ce qui la sépare du dernier envoi. */
function Pinned({
  collectionId,
  itemId,
  id,
  latest,
  onUnpin,
}: {
  collectionId: string;
  itemId: string;
  id: number;
  latest?: number;
  onUnpin(): void;
}) {
  const { i18n, transport, language } = useApp();
  const { t } = i18n;
  const { value, error } = useAnswer(
    useCallback(async () => {
      const detail = await transport.historyGet(collectionId, id);
      if (!detail || latest === undefined) return { detail };
      const ignores = await transport.responseDiffIgnores(collectionId, itemId);
      const changes: Change[] = [];
      const summary = await transport.responseDiff(
        collectionId,
        saved(id),
        saved(latest),
        ignores,
        false,
        (change) => {
          if (changes.length < MAX_CHANGES) changes.push(change);
        },
      );
      return { detail, changes, total: summary.changes };
    }, [transport, collectionId, itemId, id, latest]),
  );
  const row = value?.detail?.row;
  return (
    <Block
      title={t("panel-pinned")}
      action={
        <Button variant="ghost" onClick={onUnpin}>
          {t("panel-unpin")}
        </Button>
      }
    >
      <ErrorText error={error} />
      {value && !row && <p className="text-fg-muted">{t("panel-history-gone")}</p>}
      {row && (
        <p className="flex flex-wrap gap-x-2">
          <Status row={row} />
          <span>{formatMs(row.durationMs ?? 0, language)}</span>
          <span>{formatSize(row.size ?? 0, language)}</span>
          <span className="text-fg-muted">
            {row.sentAt && new Date(row.sentAt).toLocaleString(language)}
          </span>
        </p>
      )}
      {value?.detail && (
        <details>
          <summary className="cursor-pointer text-fg-muted">{t("history-response")}</summary>
          <Body text={value.detail.responseBody} />
        </details>
      )}
      {value?.changes && (
        <>
          <p role="status">{t("panel-pinned-changes", { count: value.total })}</p>
          <ul className="flex max-h-60 flex-col gap-1 overflow-auto">
            {value.changes.map((change) => (
              <li key={`${change.kind}:${change.path}`} className="min-w-0 break-all">
                <span className={cn("font-semibold", COLOR[change.kind])}>
                  {t(`diff-${change.kind}`)}
                </span>{" "}
                <code>{change.path}</code>{" "}
                <span className="text-fg-muted">
                  {[change.before, change.after].filter((side) => side != null).join(" → ")}
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
    </Block>
  );
}
