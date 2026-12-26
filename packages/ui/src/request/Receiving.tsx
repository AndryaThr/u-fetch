import { useEffect, useRef, useState, type ReactNode } from "react";
import type { CoreError, ResponseMeta } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { ErrorText } from "../ui/notice";
import {
  formatMs,
  formatSize,
  type LargeFile,
  type Progress,
  type ResponseViewState,
} from "./response";

/** Ce que l'on peut faire d'une réception (plan 82). */
export interface ReceptionActions {
  onAccept(): void;
  onReceive(): void;
  onResume(save: boolean): void;
  /** Mène au délai de la requête ; absent s'il ne se règle pas ici. */
  onTimeout?(): void;
}

type Saving = { name: string; location?: string };

/** Envoi en cours : étapes, avancement, question avant un gros fichier, texte reçu. */
export function Receiving({
  state,
  saving,
  onAccept,
  onReceive,
  onCancel,
}: Pick<ReceptionActions, "onAccept" | "onReceive"> & {
  state: ResponseViewState;
  saving?: Saving;
  onCancel(): void;
}) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  if (state.large) {
    return (
      <LargePrompt
        large={state.large}
        onAccept={onAccept}
        onReceive={onReceive}
        onCancel={onCancel}
      />
    );
  }
  const { dns, connected, tls } = state.stages;
  const { progress, live } = state;
  const stages = [
    dns !== undefined && t("request-response-stage-dns", { ms: formatMs(dns, language) }),
    connected !== undefined &&
      t("request-response-stage-connect", { ms: formatMs(connected, language) }),
    tls !== undefined && t("request-response-stage-tls", { ms: formatMs(tls, language) }),
  ].filter(Boolean);
  const title = saving
    ? t("receive-saving", { name: saving.name })
    : t(live === undefined ? "request-response-sending" : "receive-live");
  const heading = (
    <>
      <p role="status" className="font-semibold">
        {title}
      </p>
      {progress && <Advance progress={progress} />}
    </>
  );
  if (live !== undefined) {
    return (
      <>
        <div className="flex flex-col gap-1 px-3 py-2">{heading}</div>
        <LiveText text={live} />
      </>
    );
  }
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-2 p-3">
      {heading}
      {stages.length > 0 && <p className="text-fg-muted">{stages.join(" · ")}</p>}
    </div>
  );
}

/** Quantité reçue, total et temps restant s'ils sont connus, débit. */
function Advance({ progress: { down, up, total, rate } }: { progress: Progress }) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  // Le navigateur annonce la taille compressée : elle peut être dépassée.
  const known = total !== undefined && total >= down ? total : undefined;
  const size = (bytes: number) => formatSize(bytes, language);
  const left = known !== undefined && rate ? (known - down) / rate : undefined;
  const facts = [
    known === undefined
      ? t("request-response-progress", { down: size(down), up: size(up) })
      : t("receive-progress-of", { down: size(down), total: size(known) }),
    rate !== undefined && t("receive-rate", { rate: size(rate) }),
    left !== undefined && left >= 1 && t("receive-left", { time: duration(left, language) }),
  ].filter(Boolean);
  return (
    <>
      {known !== undefined && (
        <progress
          className="h-2 w-full max-w-sm accent-accent"
          max={known || 1}
          value={down}
          aria-label={t("receive-progress")}
        />
      )}
      <p className="text-fg-muted tabular-nums">{facts.join(" · ")}</p>
    </>
  );
}

/** Durée en secondes, minutes ou heures, dans la langue de l'interface. */
function duration(seconds: number, language: string): string {
  const [value, unit] =
    seconds < 90
      ? ([seconds, "second"] as const)
      : seconds < 5400
        ? ([seconds / 60, "minute"] as const)
        : ([seconds / 3600, "hour"] as const);
  return new Intl.NumberFormat(language, {
    style: "unit",
    unit,
    maximumFractionDigits: unit === "hour" ? 1 : 0,
  }).format(value);
}

/** Fin du texte reçu ; suit l'arrivée tant que l'on reste en bas. */
function LiveText({ text }: { text: string }) {
  const { t } = useApp().i18n;
  const box = useRef<HTMLPreElement>(null);
  const follow = useRef(true);
  useEffect(() => {
    const element = box.current;
    if (element && follow.current) element.scrollTop = element.scrollHeight;
  }, [text]);
  return (
    <pre
      ref={box}
      data-zone="output"
      tabIndex={0}
      role="region"
      aria-label={t("receive-live-text")}
      className="min-h-0 flex-1 overflow-auto px-3 pb-3 whitespace-pre-wrap select-text"
      onScroll={({ currentTarget: e }) => {
        follow.current = e.scrollHeight - e.scrollTop - e.clientHeight < 24;
      }}
    >
      {text}
    </pre>
  );
}

function Facts({ rows }: { rows: (readonly [string, ReactNode] | false)[] }) {
  return (
    <dl className="grid max-w-full grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-left">
      {rows.map(
        (row) =>
          row && (
            <div key={row[0]} className="contents">
              <dt className="text-fg-muted">{row[0]}</dt>
              <dd className="min-w-0 break-all select-text">{row[1]}</dd>
            </div>
          ),
      )}
    </dl>
  );
}

/** Rien de volumineux n'est reçu sans accord. */
function LargePrompt({
  large,
  onAccept,
  onReceive,
  onCancel,
}: {
  large: LargeFile;
  onAccept(): void;
  onReceive(): void;
  onCancel(): void;
}) {
  const { i18n, language, transport } = useApp();
  const { t } = i18n;
  const [free, setFree] = useState<number>();
  useEffect(() => {
    let live = true;
    transport.freeSpace?.().then(
      (space) => live && setFree(space),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [transport]);
  const size = large.size ?? undefined;
  const short = free !== undefined && size !== undefined && size > free;
  return (
    <div
      role="alert"
      className="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 overflow-auto p-6"
    >
      <p className="font-semibold">{t("receive-large-title")}</p>
      <Facts
        rows={[
          [t("receive-file-name"), large.name],
          large.kind !== "" && [t("receive-file-type"), large.kind],
          [
            t("receive-file-size"),
            size === undefined
              ? t("receive-size-unknown", { received: formatSize(large.received ?? 0, language) })
              : formatSize(size, language),
          ],
          free !== undefined && [t("receive-free-space"), formatSize(free, language)],
        ]}
      />
      {short && <p className="max-w-md text-center text-danger">{t("receive-space-short")}</p>}
      <div className="flex flex-wrap justify-center gap-2">
        <Button variant="primary" onClick={onReceive}>
          <Icon name="action.export" />
          {t("receive-save")}
        </Button>
        <Button onClick={onAccept}>{t("receive-anyway")}</Button>
        <Button onClick={onCancel}>{t("request-cancel")}</Button>
      </div>
      <p className="max-w-md text-center text-fg-muted">{t("receive-large-hint")}</p>
    </div>
  );
}

/** Au-dessus d'une réponse coupée, reprise ou recommencée. */
export function ReceptionNotice({
  meta,
  notice,
  onResume,
  onTimeout,
}: Pick<ReceptionActions, "onResume" | "onTimeout"> & {
  meta: ResponseMeta;
  notice?: CoreError;
}) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  const { partial } = meta;
  const size = (bytes: number | null) => formatSize(bytes ?? 0, language);
  if (!partial && !meta.restarted && !notice) return null;
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-border px-3 py-1.5">
      {partial && (
        <p role="alert" className="flex-1 text-warning">
          <strong>{t(partial.error ? "receive-incomplete" : "receive-stopped")}</strong>{" "}
          {partial.expected
            ? t("receive-progress-of", { down: size(meta.size), total: size(partial.expected) })
            : t("receive-only", { down: size(meta.size) })}
          {partial.error && partial.error.code !== "http-timeout" && (
            <> {i18n.error(partial.error)}</>
          )}
          {partial.error?.code === "http-timeout" && <> {t("receive-timed-out")}</>}
          {!partial.resumable && Boolean(partial.expected) && <> {t("receive-not-resumable")}</>}
        </p>
      )}
      {!partial && meta.restarted && (
        <p role="status" className="flex-1 text-fg-muted">
          {t("receive-restarted")}
        </p>
      )}
      {partial?.error?.code === "http-timeout" && <TimeoutButton onTimeout={onTimeout} />}
      {partial?.resumable && (
        <>
          <Button onClick={() => onResume(false)}>{t("receive-resume")}</Button>
          <Button onClick={() => onResume(true)}>{t("receive-resume-save")}</Button>
        </>
      )}
      <ErrorText error={notice} className="w-full" />
    </div>
  );
}

export function TimeoutButton({ onTimeout }: Pick<ReceptionActions, "onTimeout">) {
  const { t } = useApp().i18n;
  return onTimeout && <Button onClick={onTimeout}>{t("receive-timeout-setting")}</Button>;
}

/** Contenu qui ne se lit pas comme du texte, ou déjà écrit dans un fichier. */
export function FileCard({
  meta,
  type,
  location,
  onSave,
}: {
  meta: ResponseMeta;
  type: string;
  /** Emplacement du fichier écrit ; `onSave` est alors absent. */
  location?: string;
  onSave?(): void;
}) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  return (
    <div className="flex min-h-full flex-col items-center justify-center gap-3 p-6">
      <Icon name="action.export" />
      {!onSave && <p className="font-semibold">{t("receive-saved")}</p>}
      <Facts
        rows={[
          [t("receive-file-name"), meta.fileName],
          type !== "" && [t("receive-file-type"), type],
          [t("receive-file-size"), formatSize(meta.size ?? 0, language)],
          location !== undefined && [t("receive-file-place"), location],
        ]}
      />
      {onSave && (
        <Button variant="primary" onClick={onSave}>
          <Icon name="action.export" />
          {t("receive-file-save")}
        </Button>
      )}
    </div>
  );
}
