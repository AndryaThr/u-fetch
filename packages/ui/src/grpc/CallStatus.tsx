import type { Event as RealtimeEvent } from "../bindings";
import { useApp } from "../context";
import { cn } from "../ui/cn";

interface Status {
  code: number;
  name: string;
  message?: string;
  details?: unknown[];
}

/** Statut final d'un appel gRPC, avec les détails d'erreur que le serveur a joints. */
export function CallStatus({ events }: { events: readonly RealtimeEvent[] }) {
  const { t } = useApp().i18n;
  const event = events.filter(({ kind }) => kind === "status").at(-1);
  if (!event) return null;
  const { code, name, message, details = [] } = JSON.parse(event.text) as Status;
  return (
    <section
      aria-label={t("grpc-status")}
      className="max-h-48 shrink-0 overflow-auto border-b border-border px-3 py-2 select-text"
    >
      <p role="status" className={cn("font-semibold", code === 0 ? "text-success" : "text-danger")}>
        {`${code} ${name}`}
        {message && <span className="font-normal">{` · ${message}`}</span>}
      </p>
      {details.length > 0 && (
        <pre className="font-editor whitespace-pre-wrap">{JSON.stringify(details, null, 2)}</pre>
      )}
    </section>
  );
}
