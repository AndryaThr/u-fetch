import { useState } from "react";
import type { ScriptReport } from "../bindings";
import { useApp } from "../context";
import { cn } from "../ui/cn";
import { Input, Select } from "../ui/field";

const FILTERS = ["all", "log", "warn", "error", "network"] as const;

/** Console : journaux et erreurs des scripts, échanges de `pm.sendRequest`. */
export function ScriptConsole({ reports }: { reports: readonly ScriptReport[] }) {
  const { t } = useApp().i18n;
  const [filter, setFilter] = useState<string>("all");
  const [query, setQuery] = useState("");
  const rows = reports.flatMap((report) => [
    ...report.logs.map((log) => {
      const level = log.level.toLowerCase();
      return { kind: level === "warning" ? "warn" : level, text: log.message };
    }),
    ...report.errors.map(({ message, line }) => ({
      kind: "error",
      text: typeof line === "number" ? `${message} (${t("viewer-test-line", { line })})` : message,
    })),
    ...report.sent.map(({ method, url, error, code }) => ({
      kind: "network",
      text: error
        ? t("viewer-console-network-error", { method, url, error })
        : t("viewer-console-network-ok", { method, url, code: code ?? 0 }),
    })),
  ]);
  const wanted = query.trim().toLowerCase();
  const shown = rows.filter(
    (row) => (filter === "all" || row.kind === filter) && row.text.toLowerCase().includes(wanted),
  );
  return (
    <div className="flex flex-col gap-2">
      <div className="flex gap-2">
        <Select
          aria-label={t("viewer-console-filter")}
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        >
          {FILTERS.map((kind) => (
            <option key={kind} value={kind}>
              {t(`viewer-console-filter-${kind}`)}
            </option>
          ))}
        </Select>
        <Input
          type="search"
          className="flex-1"
          aria-label={t("viewer-console-search")}
          placeholder={t("viewer-console-search")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </div>
      {shown.length === 0 && <p className="text-fg-muted">{t("viewer-console-empty")}</p>}
      <ol data-zone="console" className="select-text">
        {shown.map((row, index) => (
          <li
            key={index}
            className={cn(
              "border-b border-border py-1 whitespace-pre-wrap",
              row.kind === "error" && "text-danger",
              row.kind === "warn" && "text-warning",
            )}
          >
            {row.text}
          </li>
        ))}
      </ol>
    </div>
  );
}
