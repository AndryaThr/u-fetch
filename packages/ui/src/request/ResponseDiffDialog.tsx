import { useEffect, useRef, useState } from "react";
import type { Change, DiffSummary, HistoryQuery, HistoryRow, ResponseRef } from "../bindings";
import { useApp } from "../context";
import { Patch } from "../git/Changes";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Input, Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";

const HISTORY: HistoryQuery = { text: null, status: null, method: null, offset: 0, limit: 100 };
const COLOR = { added: "text-success", removed: "text-danger", modified: "text-warning" };

/** Clé de liste d'une source : `live:<execId>` ou `history:<id>`. */
function refKey(ref: ResponseRef): string {
  if (ref.kind === "live") return `live:${ref.execId}`;
  if (ref.kind === "history") return `history:${ref.id ?? ""}`;
  return "text";
}

function parseRef(value: string): ResponseRef | undefined {
  if (value.startsWith("live:")) {
    const execId = Number(value.slice(5));
    return Number.isFinite(execId) ? { kind: "live", execId } : undefined;
  }
  if (value.startsWith("history:")) {
    const id = Number(value.slice(8));
    return Number.isFinite(id) ? { kind: "history", id } : undefined;
  }
  return undefined;
}

/** Diff sémantique de deux réponses, avec ses chemins ignorés (plan 39). */
export function ResponseDiffDialog({
  collectionId,
  itemId,
  liveExecId,
  initialA,
  initialB,
  onClose,
}: {
  collectionId: string;
  /** Requête dont on mémorise les chemins ignorés. */
  itemId?: string;
  /** Réponse encore en mémoire à proposer en source. */
  liveExecId?: number;
  initialA?: ResponseRef;
  initialB?: ResponseRef;
  onClose(): void;
}) {
  const { i18n, transport, language } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const [rows, setRows] = useState<readonly HistoryRow[]>([]);
  const [chosenA, setA] = useState<string | undefined>(
    initialA ? refKey(initialA) : liveExecId !== undefined ? `live:${liveExecId}` : undefined,
  );
  const [chosenB, setB] = useState<string | undefined>(initialB ? refKey(initialB) : undefined);
  const [ignores, setIgnores] = useState<readonly string[]>([]);
  const [draft, setDraft] = useState("");
  const [byId, setById] = useState(false);
  const [changes, setChanges] = useState<readonly Change[]>();
  const [summary, setSummary] = useState<DiffSummary>();
  const sequence = useRef(0);

  useEffect(() => {
    let current = true;
    transport
      .historyQuery(collectionId, HISTORY)
      .then((found) => current && setRows(found), setError);
    if (itemId) {
      transport
        .responseDiffIgnores(collectionId, itemId)
        .then((found) => current && setIgnores(found), setError);
    }
    return () => {
      current = false;
    };
  }, [transport, collectionId, itemId, setError]);

  const firstRow = rows.find((row) => row.id !== null);
  const a = chosenA ?? (firstRow?.id != null ? `history:${firstRow.id}` : "");
  const otherRow = rows.find((row) => row.id !== null && `history:${row.id}` !== a);
  const b = chosenB ?? (otherRow?.id != null ? `history:${otherRow.id}` : "");

  const collect = async (
    left: ResponseRef,
    right: ResponseRef,
    list: readonly string[],
    matchById: boolean,
  ) => {
    const collected: Change[] = [];
    const result = await transport.responseDiff(
      collectionId,
      left,
      right,
      [...list],
      matchById,
      (change) => collected.push(change),
    );
    return { collected, result };
  };

  const compareWith = async (
    nextA: string,
    nextB: string,
    list: readonly string[],
    matchById: boolean,
  ) => {
    const left = parseRef(nextA);
    const right = parseRef(nextB);
    if (!left || !right) return;
    const token = ++sequence.current;
    setChanges(undefined);
    setSummary(undefined);
    const { collected, result } = await collect(left, right, list, matchById);
    if (token !== sequence.current) return;
    setChanges(collected);
    setSummary(result);
  };
  const compare = () => void run(() => compareWith(a, b, ignores, byId));

  const addIgnore = (path: string) => {
    const clean = path.trim();
    if (!clean || ignores.includes(clean)) return;
    void run(async () => {
      const next = itemId
        ? await transport.responseDiffIgnoreAdd(collectionId, itemId, clean)
        : [...ignores, clean];
      setIgnores(next);
      setDraft("");
      await compareWith(a, b, next, byId);
    });
  };

  const removeIgnore = (path: string) => {
    void run(async () => {
      const next = itemId
        ? await transport.responseDiffIgnoreRemove(collectionId, itemId, path)
        : ignores.filter((value) => value !== path);
      setIgnores(next);
      if (changes !== undefined) await compareWith(a, b, next, byId);
    });
  };

  const rowLabel = (row: HistoryRow) =>
    [
      row.sentAt ? new Date(row.sentAt).toLocaleString(language) : "—",
      row.status === null ? "—" : String(row.status),
      row.url,
    ].join(" · ");
  const sources = (
    <>
      <option value="">{t("compare-choose")}</option>
      {liveExecId !== undefined && (
        <option value={`live:${liveExecId}`}>{t("compare-live")}</option>
      )}
      {rows.map((row) =>
        row.id === null ? null : (
          <option key={row.id} value={`history:${row.id}`}>
            {rowLabel(row)}
          </option>
        ),
      )}
    </>
  );

  return (
    <Dialog
      title={t("compare-title")}
      className="top-[5vh] h-[90vh] max-h-[90vh] w-[min(1000px,95vw)]"
      onClose={onClose}
    >
      <div className="flex flex-wrap items-end gap-2">
        <Field label={t("compare-source-a")}>
          <Select value={a} onChange={(event) => setA(event.target.value)}>
            {sources}
          </Select>
        </Field>
        <Field label={t("compare-source-b")}>
          <Select value={b} onChange={(event) => setB(event.target.value)}>
            {sources}
          </Select>
        </Field>
        <label className="flex h-control items-center gap-1.5">
          <input
            type="checkbox"
            checked={byId}
            onChange={(event) => setById(event.target.checked)}
          />
          {t("compare-by-id")}
        </label>
        <Button variant="primary" disabled={busy || !a || !b} onClick={compare}>
          {t("compare-run")}
        </Button>
      </div>
      <section className="flex flex-col gap-1.5">
        <h3 className="font-semibold">{t("compare-ignores")}</h3>
        {ignores.length === 0 && <p className="text-fg-muted">{t("compare-ignore-none")}</p>}
        <ul className="flex flex-wrap gap-1.5">
          {ignores.map((path) => (
            <li
              key={path}
              className="flex items-center gap-1 rounded-md border border-border px-2 py-0.5"
            >
              <code>{path}</code>
              <Button
                variant="ghost"
                size="icon"
                aria-label={t("compare-ignore-remove", { path })}
                title={t("compare-ignore-remove", { path })}
                onClick={() => removeIgnore(path)}
              >
                ×
              </Button>
            </li>
          ))}
        </ul>
        <form
          className="flex gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            addIgnore(draft);
          }}
        >
          <Input
            className="flex-1"
            aria-label={t("compare-ignore-field")}
            placeholder={t("compare-ignore-placeholder")}
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
          />
          <Button type="submit" disabled={busy || !draft.trim()}>
            {t("compare-ignore-add")}
          </Button>
        </form>
      </section>
      <ErrorText error={error} />
      <div className="min-h-0 flex-1 overflow-auto border-t border-border pt-2">
        {summary && (
          <p role="status" className="text-fg-muted">
            {t("compare-summary", {
              format: t(`compare-format-${summary.format}`),
              count: summary.changes,
            })}
          </p>
        )}
        {changes === undefined ? (
          <p className="text-fg-muted">{busy ? t("compare-streaming") : t("compare-idle")}</p>
        ) : changes.length === 0 ? (
          <p className="text-fg-muted">{t("compare-identical")}</p>
        ) : (
          <ul className="flex flex-col gap-2">
            {changes.map((change) => (
              <li key={`${change.kind}:${change.path}`}>
                <p className="flex flex-wrap items-baseline gap-2">
                  <span className={cn("font-semibold", COLOR[change.kind])}>
                    {t(`diff-${change.kind}`)}
                  </span>
                  <code className="break-all">{change.path}</code>
                  {change.patch ? (
                    <span className="text-fg-muted">
                      {t("diff-lines", { count: Math.max(change.additions, change.deletions) })}
                    </span>
                  ) : (
                    <span className="min-w-0 break-all whitespace-pre-wrap text-fg-muted">
                      {[change.before, change.after].filter((value) => value != null).join(" → ")}
                    </span>
                  )}
                  {!ignores.includes(change.path) && (
                    <Button
                      variant="ghost"
                      aria-label={t("compare-ignore-this")}
                      onClick={() => addIgnore(change.path)}
                    >
                      {t("compare-ignore-this")}
                    </Button>
                  )}
                </p>
                {change.patch && <Patch text={change.patch} />}
              </li>
            ))}
          </ul>
        )}
      </div>
      <DialogActions>
        <Button onClick={onClose}>{t("diagnostics-close")}</Button>
      </DialogActions>
    </Dialog>
  );
}
