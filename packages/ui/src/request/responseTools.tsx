import { useEffect, useEffectEvent, useState } from "react";
import type { JsonValue, Matches, TablePage } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Input } from "../ui/field";
import { Menu, MenuItem } from "../ui/menu";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";
import { CodeEditor } from "./CodeEditor";
import { JSONPATH_PLACEHOLDER } from "./response";

const ASSERTIONS = ["equal", "type", "exists", "regex", "length"] as const;
type Assertion = (typeof ASSERTIONS)[number];

/** Valeur attendue par l'assertion `kind` pour la valeur observée. */
export function expectedOf(kind: Assertion, value: JsonValue): JsonValue {
  switch (kind) {
    case "equal":
      return value;
    case "exists":
      return null;
    case "type":
      if (value === null) return "null";
      return Array.isArray(value) ? "array" : typeof value;
    case "regex": {
      const text = typeof value === "string" ? value : JSON.stringify(value);
      return `^${text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`;
    }
    case "length":
      if (typeof value === "string" || Array.isArray(value)) return value.length;
      return value && typeof value === "object" ? Object.keys(value).length : String(value).length;
  }
}

type Result = Matches | { page: TablePage; path: string };

/** JSONPath ou XPath sur la réponse : filtrer, voir en tableau, ou générer une assertion. */
export function PathTools({
  execId,
  xml = false,
  start = xml ? "/*" : "$",
  table: tableFirst = false,
  onAssertion,
  onSchema,
  hasSchema,
}: {
  execId: number;
  /** Réponse XML : le chemin est un XPath. */
  xml?: boolean;
  /** Chemin de départ. */
  start?: string;
  /** Ouvre directement le tableau de la réponse. */
  table?: boolean;
  /** Code JavaScript à ajouter au script post-réponse ; absent si la requête n'en a pas. */
  onAssertion?(code: string): void;
  /** Schéma de la réponse entière à attendre ; absent si la requête n'a pas d'attentes. */
  onSchema?(schema: JsonValue | undefined): void;
  /** La requête attend déjà un schéma : on peut le retirer. */
  hasSchema?: boolean;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const [path, setPath] = useState(start);
  const [result, setResult] = useState<Result>();
  const wanted = path.trim() || start;

  const table = (from: string, offset: number) =>
    run(async () => {
      const page = await transport.responseTable(execId, from === "$" ? null : from, offset, 100);
      setResult({ page, path: from });
    });
  const openTable = useEffectEvent(() => void table(start, 0));
  useEffect(() => {
    if (tableFirst) openTable();
  }, [tableFirst]);
  const assert = (kind: Assertion) =>
    run(async () => {
      const matches = await transport.responseJsonpath(execId, wanted);
      const [value] = matches.values;
      if (value === undefined) {
        // Rien à cet endroit : montrer le résultat vide plutôt qu'un test faux.
        setResult(matches);
        return;
      }
      onAssertion?.(await transport.assertionGenerate(wanted, kind, expectedOf(kind, value)));
    });
  const shown = result && "page" in result ? result.page : undefined;
  const next = shown ? (shown.offset ?? 0) + shown.rows.length : 0;

  return (
    <div className="flex max-h-[60%] shrink-0 flex-col gap-2 border-b border-border p-2">
      <form
        className="flex flex-wrap items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          void run(async () => setResult(await transport.responseJsonpath(execId, wanted)));
        }}
      >
        <Input
          autoFocus
          className="min-w-40 flex-1 font-editor"
          aria-label={t(xml ? "viewer-xpath" : "viewer-jsonpath")}
          placeholder={xml ? undefined : JSONPATH_PLACEHOLDER}
          value={path}
          onChange={(e) => setPath(e.target.value)}
        />
        <Button type="submit" disabled={busy}>
          {t("viewer-filter")}
        </Button>
        {!xml && (
          <Button disabled={busy} onClick={() => void table(wanted, 0)}>
            {t("viewer-table")}
          </Button>
        )}
        {onAssertion && (
          <Menu
            trigger={
              <Button disabled={busy}>
                <Icon name="action.new" />
                {t("assertion-menu-label")}
              </Button>
            }
          >
            {ASSERTIONS.map((kind) => (
              <MenuItem key={kind} onSelect={() => void assert(kind)}>
                {t(`assertion-menu-${kind}`)}
              </MenuItem>
            ))}
            {!xml && onSchema && (
              <MenuItem
                onSelect={() =>
                  void run(async () => onSchema(await transport.responseSchema(execId)))
                }
              >
                {t("assertion-menu-schema")}
              </MenuItem>
            )}
            {onSchema && hasSchema && (
              <MenuItem onSelect={() => onSchema(undefined)}>
                {t("assertion-menu-schema-remove")}
              </MenuItem>
            )}
          </Menu>
        )}
        {result && (
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("diagnostics-close")}
            onClick={() => {
              setResult(undefined);
              setError(undefined);
            }}
          >
            <Icon name="action.close" />
          </Button>
        )}
      </form>
      <ErrorText error={error} />
      {result && "values" in result && result.more && (
        <p className="text-xs text-muted-foreground">
          {t("viewer-filter-more", { count: result.values.length })}
        </p>
      )}
      {result && "values" in result && (
        <div className="h-48 shrink-0 overflow-hidden rounded-md border border-border">
          <CodeEditor
            readOnly
            label={t("viewer-filter")}
            language="json"
            value={JSON.stringify(result.values, null, 2)}
          />
        </div>
      )}
      {shown && result && "path" in result && (
        <>
          <div className="min-h-0 overflow-auto rounded-md border border-border">
            <table data-zone="output" className="w-full select-text">
              <thead>
                <tr>
                  {shown.columns.map((column) => (
                    <th
                      key={column}
                      scope="col"
                      className="sticky top-0 bg-bg-subtle px-2 py-1 text-left"
                    >
                      {column}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {shown.rows.map((row, index) => (
                  <tr key={index} className="border-t border-border">
                    {row.map((cell, column) => (
                      <td key={column} className="max-w-80 truncate px-2 py-1">
                        {typeof cell === "object" ? JSON.stringify(cell) : String(cell)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <p className="flex items-center gap-2 text-fg-muted">
            {shown.rows.length === 0
              ? t("viewer-table-empty")
              : t("viewer-table-count", { shown: next, total: shown.total ?? 0 })}
            {next < (shown.total ?? 0) && (
              <Button disabled={busy} onClick={() => void table(result.path, next)}>
                {t("viewer-table-next")}
              </Button>
            )}
          </p>
        </>
      )}
    </div>
  );
}

/** Fige la réponse en instantané commité à côté de la requête (plan 27). */
export function SnapshotDialog({
  onSave,
  onClose,
}: {
  /** Renvoie le chemin du fichier écrit. */
  onSave(name: string, ignore: string[]): Promise<string>;
  onClose(): void;
}) {
  const { t } = useApp().i18n;
  const { busy, error, run } = useTask();
  const [name, setName] = useState("reference");
  const [ignore, setIgnore] = useState("");
  const [saved, setSaved] = useState<string>();
  return (
    <Dialog title={t("snapshot-open")} onClose={onClose}>
      <form
        className="flex flex-col gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          void run(async () => {
            const paths = ignore
              .split(/[\n,]/)
              .map((item) => item.trim())
              .filter(Boolean);
            setSaved(await onSave(name.trim(), paths));
          });
        }}
      >
        <Field label={t("snapshot-name")}>
          <Input value={name} onChange={(e) => setName(e.target.value)} />
        </Field>
        <Field label={t("snapshot-ignore")}>
          <Input
            placeholder={t("snapshot-ignore-placeholder")}
            value={ignore}
            onChange={(e) => setIgnore(e.target.value)}
          />
        </Field>
        <ErrorText error={error} />
        {saved && (
          <p role="status" className="text-fg-muted">
            {t("snapshot-saved", { path: saved })}
          </p>
        )}
        <DialogActions>
          <Button onClick={onClose}>{t("diagnostics-close")}</Button>
          <Button type="submit" variant="primary" disabled={busy || !name.trim()}>
            {t("snapshot-save")}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
