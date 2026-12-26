import { useEffect, useState } from "react";
import type { InspectEntry, Inspection, PagePreview } from "../bindings";
import { useApp } from "../context";
import { cn } from "../ui/cn";
import { Select } from "../ui/field";
import { formatMs, formatSize, hexDump } from "./response";

const VIEWS = ["all", "frames", "bytes"] as const;
type View = (typeof VIEWS)[number];

const shown = (view: View, { kind }: InspectEntry) =>
  view === "all" || (view === "frames" ? kind === "frame" : kind === "headers" || kind === "data");

function contentOf({ binary, text }: InspectEntry): string {
  return binary ? hexDump(Uint8Array.from(atob(text), (char) => char.charCodeAt(0))) : text;
}

function Facts({ rows }: { rows: (readonly [string, string | null | undefined])[] }) {
  return (
    <dl
      data-zone="output"
      className="grid grid-cols-[minmax(120px,auto)_1fr] gap-x-4 gap-y-1 select-text"
    >
      {rows
        .filter(([, value]) => value)
        .map(([name, value]) => (
          <div key={name} className="contents">
            <dt className="text-fg-muted">{name}</dt>
            <dd className="break-all">{value}</dd>
          </div>
        ))}
    </dl>
  );
}

/** Ce qui s'est passé sur le réseau : connexion, TLS, octets et trames (plan 49). */
export default function InspectionView({ execId, page }: { execId: number; page?: PagePreview }) {
  return (
    <div className="flex flex-col gap-4">
      <Exchange execId={execId} />
      {page && page.resources.length > 0 && <PageRequests page={page} />}
    </div>
  );
}

/** Demandes de l'aperçu, réussies ou non (plan 79). */
function PageRequests({ page }: { page: PagePreview }) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  return (
    <section aria-label={t("inspection-page")} className="flex flex-col gap-2">
      <h2 className="font-semibold">{t("inspection-page")}</h2>
      <ul className="flex flex-col gap-1.5">
        {page.resources.map(({ url, kind, status, size, durationMs, error }, index) => (
          <li key={index} className="flex flex-col">
            <span className="break-all select-text">{url}</span>
            <span className="text-fg-muted">
              {[
                t(`inspection-page-${kind}`),
                status,
                !error && formatSize(size ?? 0, language),
                formatMs(durationMs ?? 0, language),
              ]
                .filter(Boolean)
                .join(" · ")}
            </span>
            {error && <span className="text-danger">{i18n.error(error)}</span>}
          </li>
        ))}
      </ul>
    </section>
  );
}

function Exchange({ execId }: { execId: number }) {
  const { i18n, transport, language } = useApp();
  const { t } = i18n;
  const [found, setFound] = useState<Inspection | null>();
  const [view, setView] = useState<View>("all");
  const [selected, setSelected] = useState<number>();
  useEffect(() => {
    let live = true;
    transport
      .responseInspection(execId)
      .catch(() => null)
      .then((value) => live && setFound(value));
    return () => {
      live = false;
    };
  }, [transport, execId]);
  if (found === undefined) return null;
  if (found === null) return <p className="text-fg-muted">{t("inspection-none")}</p>;

  const { connection, tls, entries, truncated } = found;
  const address = (ip?: string | null, port?: number | null) =>
    ip && `${ip.includes(":") ? `[${ip}]` : ip}${port ? `:${port}` : ""}`;
  const date = (at: number | null) =>
    new Date(at ?? 0).toLocaleString(language, { dateStyle: "medium", timeStyle: "short" });
  const rows = entries
    .map((entry, index) => ({ entry, index }))
    .filter(({ entry }) => shown(view, entry));
  const detail = selected === undefined ? undefined : entries[selected];
  return (
    <div className="flex flex-col gap-4">
      <section aria-label={t("inspection-connection")} className="flex flex-col gap-1">
        <h2 className="font-semibold">{t("inspection-connection")}</h2>
        <Facts
          rows={[
            [t("inspection-remote"), address(connection.remoteIp, connection.remotePort)],
            [t("inspection-local"), address(connection.localIp, connection.localPort)],
            [
              t("inspection-reused"),
              t(connection.reused ? "inspection-reused-yes" : "inspection-reused-no"),
            ],
          ]}
        />
      </section>
      {tls && (
        <section aria-label={t("inspection-tls")} className="flex flex-col gap-1">
          <h2 className="font-semibold">{t("inspection-tls")}</h2>
          <Facts
            rows={[
              [t("inspection-tls-version"), tls.version],
              [t("inspection-tls-cipher"), tls.cipher],
              ["ALPN", tls.alpn],
            ]}
          />
          {tls.certificates.map((certificate, index) => (
            <details key={index} open={index === 0}>
              <summary className="cursor-pointer">
                {t("inspection-certificate", { subject: certificate.subject })}
              </summary>
              <div className="py-1 pl-4">
                <Facts
                  rows={[
                    [t("inspection-issuer"), certificate.issuer],
                    [t("inspection-names"), certificate.names.join(", ")],
                    [
                      t("inspection-validity"),
                      `${date(certificate.notBefore)} → ${date(certificate.notAfter)}`,
                    ],
                    [t("inspection-serial"), certificate.serial],
                    ["SHA-256", certificate.sha256],
                  ]}
                />
              </div>
            </details>
          ))}
        </section>
      )}
      <section aria-label={t("inspection-exchange")} className="flex flex-col gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="font-semibold">{t("inspection-exchange")}</h2>
          <Select
            aria-label={t("inspection-view")}
            value={view}
            onChange={(e) => setView(e.target.value as View)}
          >
            {VIEWS.map((name) => (
              <option key={name} value={name}>
                {t(`inspection-view-${name}`)}
              </option>
            ))}
          </Select>
          {truncated && <span className="text-warning">{t("inspection-truncated")}</span>}
        </div>
        {rows.length === 0 && <p className="text-fg-muted">{t("inspection-empty")}</p>}
        <ul className="font-editor">
          {rows.map(({ entry, index }) => (
            <li key={index}>
              <button
                type="button"
                aria-expanded={selected === index}
                className={cn(
                  "flex w-full gap-3 px-1 text-left hover:bg-bg-subtle",
                  selected === index && "bg-bg-subtle",
                )}
                onClick={() => setSelected(selected === index ? undefined : index)}
              >
                <span className="w-20 shrink-0 text-right text-fg-muted">
                  {formatMs(entry.at ?? 0, language)}
                </span>
                <span
                  {...(entry.sent === null
                    ? { "aria-hidden": true }
                    : {
                        role: "img",
                        "aria-label": t(entry.sent ? "inspection-sent" : "inspection-received"),
                      })}
                >
                  {entry.sent === null ? "•" : entry.sent ? "↑" : "↓"}
                </span>
                <span className="w-36 shrink-0 truncate">
                  {entry.frame
                    ? `${entry.frame} · ${entry.stream}`
                    : t(`inspection-kind-${entry.kind}`)}
                </span>
                <span className="w-20 shrink-0 text-right text-fg-muted">
                  {entry.kind === "info" ? "" : formatSize(entry.size ?? 0, language)}
                </span>
                <span className="min-w-0 flex-1 truncate">
                  {entry.binary ? t("inspection-binary") : entry.text.split(/\r?\n/, 1)[0]}
                </span>
              </button>
              {selected === index && detail && (
                <pre
                  tabIndex={0}
                  className="max-h-96 overflow-auto border-l border-border p-2 pl-4 whitespace-pre-wrap select-text"
                >
                  {contentOf(detail)}
                </pre>
              )}
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}
