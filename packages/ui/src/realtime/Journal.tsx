import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import type { Event as RealtimeEvent } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { CodeEditor } from "../request/CodeEditor";
import { formatMs, formatSize, hexDump } from "../request/response";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Empty } from "../ui/empty";
import { Input, Select } from "../ui/field";
import { filterEvents, rates, type Filter, type LiveState } from "./live";

const ROW = 26;
const PREVIEW = 300;
const ARROWS = { sent: "↑", received: "↓", system: "•" } as const;
const NO_FILTER: Filter = { direction: "all", kind: "", query: "", regex: false };
/** Codes de fermeture expliqués (RFC 6455, §7.4, et registre IANA). */
const CLOSE_CODES = [
  1000, 1001, 1002, 1003, 1005, 1006, 1007, 1008, 1009, 1010, 1011, 1012, 1013, 1014, 1015,
];
type TimeMode = "clock" | "elapsed" | "delta";
type View = "pretty" | "raw" | "hex" | "base64";

const bytesOf = (event: RealtimeEvent) =>
  event.binary
    ? Uint8Array.from(atob(event.text), (char) => char.charCodeAt(0))
    : new TextEncoder().encode(event.text);

function base64Of(event: RealtimeEvent): string {
  if (event.binary) return event.text;
  let binary = "";
  for (const byte of bytesOf(event)) binary += String.fromCharCode(byte);
  return btoa(binary);
}

/** Contenu d'un message dans la vue demandée ; jamais interprété comme du HTML. */
export function contentOf(event: RealtimeEvent, view: View): string {
  if (view === "hex") return hexDump(bytesOf(event));
  if (view === "base64") return base64Of(event);
  if (view === "pretty" && !event.binary) {
    try {
      return JSON.stringify(JSON.parse(event.text), null, 2);
    } catch {
      return event.text;
    }
  }
  return event.text;
}

/** Code d'un message de fermeture, avec sa signification s'il est connu. */
export function closeCode(event: RealtimeEvent): number | undefined {
  if (event.kind !== "close" || !event.detail) return undefined;
  const { code } = JSON.parse(event.detail) as { code?: unknown };
  return typeof code === "number" ? code : undefined;
}

/** Deux messages côte à côte, lignes propres à chacun colorées. */
function Compare({ left, right }: { left: RealtimeEvent; right: RealtimeEvent }) {
  const texts = [contentOf(left, "pretty").split("\n"), contentOf(right, "pretty").split("\n")];
  const sets = texts.map((lines) => new Set(lines));
  return (
    <div className="grid min-h-0 flex-1 grid-cols-2 divide-x divide-border overflow-auto font-editor">
      {texts.map((lines, side) => (
        <pre key={side} className="p-2 whitespace-pre-wrap select-text">
          {lines.map((line, index) => (
            <div
              key={index}
              className={cn(
                !sets[1 - side]!.has(line) &&
                  (side === 0
                    ? "bg-diff-removed-bg text-diff-removed"
                    : "bg-diff-added-bg text-diff-added"),
              )}
            >
              {line || " "}
            </div>
          ))}
        </pre>
      ))}
    </div>
  );
}

function Detail({
  event,
  pinned,
  onPin,
  onAcknowledge,
}: {
  event: RealtimeEvent;
  onAcknowledge?(seq: number, accept: boolean): void;
  pinned?: RealtimeEvent;
  onPin(event: RealtimeEvent | undefined): void;
}) {
  const { t } = useApp().i18n;
  const [view, setView] = useState<View>("pretty");
  const [comparing, setComparing] = useState(false);
  const code = closeCode(event);
  const text = contentOf(event, view);
  const json = view === "pretty" && !event.binary && /^\s*[[{]/.test(text);
  const isPinned = pinned?.seq === event.seq;
  return (
    <div className="flex h-56 shrink-0 flex-col border-t border-border">
      <div className="flex items-center gap-2 border-b border-border px-2 py-1">
        <Select
          aria-label={t("realtime-view")}
          value={view}
          onChange={(e) => setView(e.target.value as View)}
        >
          {(["pretty", "raw", "hex", "base64"] as const).map((name) => (
            <option key={name} value={name}>
              {t(`realtime-view-${name}`)}
            </option>
          ))}
        </Select>
        {code !== undefined && (
          <span className="truncate text-fg-muted">
            {code}
            {CLOSE_CODES.includes(code) && ` · ${t(`realtime-close-${code}`)}`}
          </span>
        )}
        {code === undefined && event.detail && (
          <span className="truncate font-editor text-fg-muted" title={event.detail}>
            {event.detail}
          </span>
        )}
        <span className="flex-1" />
        {onAcknowledge &&
          event.direction === "received" &&
          ["text", "binary"].includes(event.kind) &&
          ([true, false] as const).map((accept) => (
            <Button key={String(accept)} onClick={() => onAcknowledge(event.seq, accept)}>
              {t(accept ? "stomp-ack" : "stomp-nack")}
            </Button>
          ))}
        {pinned && !isPinned && (
          <Button variant="ghost" aria-pressed={comparing} onClick={() => setComparing(!comparing)}>
            {t("realtime-compare-pinned")}
          </Button>
        )}
        <Button
          variant="ghost"
          size="icon"
          aria-pressed={isPinned}
          aria-label={t("realtime-pin")}
          title={t("realtime-pin")}
          onClick={() => onPin(isPinned ? undefined : event)}
        >
          <Icon name="action.pin" />
        </Button>
        <Button
          variant="ghost"
          size="icon"
          aria-label={t("realtime-copy")}
          title={t("realtime-copy")}
          onClick={() => void navigator.clipboard.writeText(text).catch(() => {})}
        >
          <Icon name="action.duplicate" />
        </Button>
      </div>
      {comparing && pinned && !isPinned ? (
        <Compare left={pinned} right={event} />
      ) : (
        <div className="min-h-0 flex-1">
          <CodeEditor
            key={json ? "json" : "text"}
            readOnly
            label={t("realtime-content")}
            language={json ? "json" : undefined}
            value={text}
          />
        </div>
      )}
    </div>
  );
}

/** Journal d'une session : seules les lignes visibles sont dans le DOM. */
export function Journal({
  state,
  onClear,
  onAcknowledge,
}: {
  state: LiveState;
  onClear(): void;
  /** Accuse ou refuse un message (STOMP, accusés manuels). */
  onAcknowledge?(seq: number, accept: boolean): void;
}) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  const [filter, setFilter] = useState<Filter>(NO_FILTER);
  const [mode, setMode] = useState<TimeMode>("clock");
  const [frozen, setFrozen] = useState<readonly RealtimeEvent[]>();
  const [selected, setSelected] = useState<RealtimeEvent>();
  const [pinned, setPinned] = useState<RealtimeEvent>();
  const container = useRef<HTMLDivElement>(null);
  const following = useRef(true);

  const source = frozen ?? state.events;
  const rows = useMemo(() => filterEvents(source, filter), [source, filter]);
  const kinds = useMemo(
    () => [...new Set(source.map((event) => event.name ?? event.kind))].sort(),
    [source],
  );
  const rate = useMemo(() => rates(state.events), [state.events]);
  // oxlint-disable-next-line react/incompatible-library -- React Compiler n'est pas utilisé.
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => container.current,
    estimateSize: () => ROW,
    overscan: 10,
  });
  // Suit la fin du journal tant qu'on ne remonte pas.
  useEffect(() => {
    if (following.current && rows.length > 0) virtualizer.scrollToIndex(rows.length - 1);
  }, [virtualizer, rows]);

  const active = selected ? rows.findIndex((event) => event.seq === selected.seq) : -1;
  const activeId = active < 0 ? undefined : `uf-rt-${selected!.seq}`;
  const onKeyDown = (e: KeyboardEvent) => {
    const step = { ArrowDown: 1, ArrowUp: -1, PageDown: 20, PageUp: -20 }[e.key];
    if (step === undefined || rows.length === 0) return;
    e.preventDefault();
    const next = Math.min(rows.length - 1, Math.max(0, active + step));
    following.current = false;
    setSelected(rows[next]);
    virtualizer.scrollToIndex(next);
  };
  const start = source[0]?.at ?? 0;
  const timeOf = (event: RealtimeEvent, index: number) => {
    const at = event.at ?? 0;
    if (mode === "elapsed") return `+${formatMs(at - start, language)}`;
    if (mode === "delta") return `Δ ${formatMs(at - (rows[index - 1]?.at ?? at), language)}`;
    return new Date(at).toLocaleTimeString(language, {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      fractionalSecondDigits: 3,
    });
  };
  function patch(change: Partial<Filter>) {
    setFilter({ ...filter, ...change });
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex flex-wrap items-center gap-2 border-b border-border p-2">
        <Select
          aria-label={t("realtime-filter-direction")}
          value={filter.direction}
          onChange={(e) => patch({ direction: e.target.value as Filter["direction"] })}
        >
          {(["all", "sent", "received", "system"] as const).map((name) => (
            <option key={name} value={name}>
              {t(`realtime-direction-${name}`)}
            </option>
          ))}
        </Select>
        <Select
          aria-label={t("realtime-filter-kind")}
          value={filter.kind}
          onChange={(e) => patch({ kind: e.target.value })}
        >
          <option value="">{t("realtime-kind-all")}</option>
          {kinds.map((kind) => (
            <option key={kind} value={kind}>
              {kind}
            </option>
          ))}
        </Select>
        <Input
          type="search"
          className="min-w-32 flex-1"
          aria-label={t("realtime-filter-text")}
          placeholder={t("realtime-filter-text")}
          value={filter.query}
          onChange={(e) => patch({ query: e.target.value })}
        />
        <label className="flex items-center gap-1.5">
          <input
            type="checkbox"
            checked={filter.regex}
            onChange={(e) => patch({ regex: e.target.checked })}
          />
          {t("realtime-filter-regex")}
        </label>
        <Select
          aria-label={t("realtime-time")}
          value={mode}
          onChange={(e) => setMode(e.target.value as TimeMode)}
        >
          {(["clock", "elapsed", "delta"] as const).map((name) => (
            <option key={name} value={name}>
              {t(`realtime-time-${name}`)}
            </option>
          ))}
        </Select>
        <Button
          variant="ghost"
          size="icon"
          aria-pressed={!!frozen}
          aria-label={t("realtime-pause")}
          title={t("realtime-pause")}
          onClick={() => setFrozen(frozen ? undefined : state.events)}
        >
          <Icon name="action.pause" />
        </Button>
        <Button
          variant="ghost"
          size="icon"
          aria-label={t("realtime-clear")}
          title={t("realtime-clear")}
          onClick={() => {
            setFrozen(undefined);
            setSelected(undefined);
            onClear();
          }}
        >
          <Icon name="action.delete" />
        </Button>
      </div>
      {rows.length === 0 ? (
        <Empty
          illustration={source.length ? "empty-search" : "empty-collection"}
          text={t(source.length ? "search-empty" : "realtime-empty")}
        />
      ) : (
        <div
          ref={container}
          role="listbox"
          tabIndex={0}
          aria-label={t("realtime-journal")}
          aria-activedescendant={activeId}
          className="min-h-0 flex-1 overflow-auto font-editor"
          onKeyDown={onKeyDown}
          onScroll={({ currentTarget: el }) => {
            following.current = el.scrollHeight - el.scrollTop - el.clientHeight < ROW * 2;
          }}
        >
          <div
            role="presentation"
            className="relative"
            style={{ height: virtualizer.getTotalSize() }}
          >
            {virtualizer.getVirtualItems().map(({ index, start: top }) => {
              const event = rows[index];
              if (!event) return null;
              const late = event.kind === "timeout";
              const orphan = event.detail?.includes('"orphan":true') === true;
              return (
                <div
                  key={event.seq}
                  id={`uf-rt-${event.seq}`}
                  role="option"
                  aria-selected={index === active}
                  aria-posinset={index + 1}
                  aria-setsize={rows.length}
                  className={cn(
                    "absolute inset-x-0 top-0 flex cursor-pointer items-center gap-3 px-3 whitespace-nowrap hover:bg-bg-hover",
                    index === active && "bg-bg-selected hover:bg-bg-selected",
                    event.direction === "system" && "text-fg-muted",
                    (event.kind === "error" || late) && "text-danger",
                  )}
                  style={{ height: ROW, transform: `translateY(${top}px)` }}
                  onClick={() => setSelected(event)}
                >
                  <span className="w-24 shrink-0 text-fg-muted">{timeOf(event, index)}</span>
                  <span
                    className="w-3 shrink-0"
                    aria-label={t(`realtime-direction-${event.direction}`)}
                  >
                    {ARROWS[event.direction]}
                  </span>
                  <span className="w-24 shrink-0 truncate">{event.name ?? event.kind}</span>
                  <span className="min-w-0 flex-1 truncate">
                    {late
                      ? t("realtime-no-reply", { seq: event.replyTo ?? 0 })
                      : event.text.slice(0, PREVIEW)}
                  </span>
                  {orphan && <span className="text-warning">{t("realtime-orphan")}</span>}
                  {typeof event.latencyMs === "number" && (
                    <span className="text-accent">{formatMs(event.latencyMs, language)}</span>
                  )}
                  <span className="w-16 shrink-0 text-right text-fg-muted">
                    {formatSize(event.size, language)}
                  </span>
                </div>
              );
            })}
          </div>
        </div>
      )}
      {selected && (
        <Detail event={selected} pinned={pinned} onPin={setPinned} onAcknowledge={onAcknowledge} />
      )}
      <p className="flex shrink-0 flex-wrap gap-x-4 border-t border-border px-3 py-1 text-fg-muted">
        <span>
          {t("realtime-totals", { sent: state.totals.sent, received: state.totals.received })}
        </span>
        <span>{formatSize(state.totals.bytes, language)}</span>
        <span>
          {t("realtime-rate", {
            messages: Math.round(rate.messages * 10) / 10,
            size: formatSize(rate.bytes, language),
          })}
        </span>
        {rate.latency !== undefined && (
          <span>{t("realtime-latency", { value: formatMs(rate.latency, language) })}</span>
        )}
      </p>
    </div>
  );
}
