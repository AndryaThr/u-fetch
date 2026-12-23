import { useRef, useState } from "react";
import type { CollectionInfo, ReplaceApplied, ReplacePreview } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Input } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";

/** Aperçu d'un remplacement, rattaché aux saisies qui l'ont produit. */
interface Preview {
  key: string;
  value: ReplacePreview;
}

type Outcome = { kind: "applied" | "undone"; value: ReplaceApplied };

/** Rechercher et remplacer, avec aperçu par fichier, sélection et annulation (plan 12, P2). */
export function SearchReplace({
  query,
  scope,
  collections,
}: {
  query: string;
  scope: string;
  collections: readonly CollectionInfo[];
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const task = useTask();
  const [replacement, setReplacement] = useState("");
  const [regex, setRegex] = useState(false);
  const [preview, setPreview] = useState<Preview>();
  const [selected, setSelected] = useState(new Set<number>());
  const [outcome, setOutcome] = useState<Outcome>();
  const request = useRef(0);
  const key = `${scope}\n${query}\n${replacement}\n${regex ? "1" : "0"}`;
  const shown = preview?.key === key ? preview.value : undefined;
  const total = shown?.edits.length ?? 0;

  const plan = () =>
    void task.run(async () => {
      const ticket = ++request.current;
      const value = await transport.searchReplacePlan(query, replacement, regex, scope || null);
      if (request.current !== ticket) return;
      setPreview({ key, value });
      setSelected(new Set<number>(value.edits.map((_, index) => index)));
    });

  const apply = (value: ReplacePreview) =>
    void task.run(async () => {
      const result = await transport.searchReplaceApply(
        value.id,
        [...selected].sort((a, b) => a - b),
      );
      request.current += 1;
      setPreview(undefined);
      setSelected(new Set<number>());
      setOutcome({ kind: "applied", value: result });
    });

  const undo = () =>
    void task.run(async () => {
      const result = await transport.searchReplaceUndo();
      // L'aperçu éventuel portait sur des fichiers que l'annulation vient de réécrire.
      request.current += 1;
      setPreview(undefined);
      setSelected(new Set<number>());
      setOutcome({ kind: "undone", value: result });
    });

  const name = (id: string) => collections.find((collection) => collection.id === id)?.name ?? id;
  const count = shown?.edits.reduce((sum, edit) => sum + edit.count, 0) ?? 0;

  return (
    <div className="flex flex-col gap-2 border-b border-border px-3 pb-3">
      <div className="flex flex-wrap items-center gap-2">
        <Input
          className="min-w-48 flex-1"
          aria-label={t("search-replace-with")}
          placeholder={t("search-replace-with")}
          value={replacement}
          onChange={(event) => setReplacement(event.target.value)}
        />
        <label className="flex items-center gap-1.5">
          <input
            type="checkbox"
            checked={regex}
            onChange={(event) => setRegex(event.target.checked)}
          />
          {t("search-replace-regex")}
        </label>
        <Button disabled={task.busy || !query} onClick={plan}>
          {t("search-replace-preview")}
        </Button>
      </div>
      <ErrorText error={task.error} />
      {outcome && (
        <div role="status" className="flex flex-wrap items-center gap-2">
          <p>
            {outcome.kind === "applied"
              ? t("search-replace-applied", {
                  files: outcome.value.files,
                  count: outcome.value.count,
                })
              : t("search-replace-undone", { files: outcome.value.files })}
          </p>
          {outcome.kind === "applied" && (
            <Button disabled={task.busy} onClick={undo}>
              {t("search-replace-undo")}
            </Button>
          )}
        </div>
      )}
      {shown && (
        <section aria-label={t("search-replace-preview-title")} className="flex flex-col gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <p role="status">
              {shown.edits.length
                ? t("search-replace-summary", { files: shown.edits.length, count })
                : shown.skipped.length
                  ? ""
                  : t("search-replace-empty")}
            </p>
            {shown.edits.length > 0 && (
              <>
                <Button
                  disabled={task.busy}
                  onClick={() =>
                    setSelected(new Set<number>(Array.from({ length: total }, (_, index) => index)))
                  }
                >
                  {t("search-replace-select-all")}
                </Button>
                <Button disabled={task.busy} onClick={() => setSelected(new Set<number>())}>
                  {t("search-replace-select-none")}
                </Button>
                <Button
                  variant="primary"
                  disabled={task.busy || selected.size === 0}
                  onClick={() => apply(shown)}
                >
                  {t("search-replace-apply")}
                </Button>
              </>
            )}
          </div>
          {shown.skipped.length > 0 && (
            <details className="text-warning">
              <summary className="cursor-pointer">
                {t("search-replace-skipped", { count: shown.skipped.length })}
              </summary>
              <ul className="pl-4 text-fg-muted">
                {shown.skipped.map((skip) => (
                  <li key={`${skip.collectionId}\n${skip.path}`}>
                    {t("search-replace-skipped-entry", {
                      path: skip.path,
                      error: i18n.error(skip.error),
                    })}
                  </li>
                ))}
              </ul>
            </details>
          )}
          {shown.edits.length > 0 && (
            <ul className="flex min-h-0 flex-col gap-2 overflow-auto">
              {shown.edits.map((edit, index) => (
                <li
                  key={`${edit.collectionId}\n${edit.path}`}
                  className="rounded-md border border-border p-2"
                >
                  <label className="flex min-w-0 items-center gap-2">
                    <input
                      type="checkbox"
                      checked={selected.has(index)}
                      onChange={(event) => {
                        const next = new Set(selected);
                        if (event.target.checked) next.add(index);
                        else next.delete(index);
                        setSelected(next);
                      }}
                    />
                    <span className="truncate font-editor" title={edit.path}>
                      {edit.path}
                    </span>
                    <span className="text-fg-muted">
                      {t("search-replace-count", { count: edit.count })}
                    </span>
                    <span className="ml-auto text-fg-muted">{name(edit.collectionId)}</span>
                  </label>
                  <div className="grid gap-2 pt-2 md:grid-cols-2">
                    <figure className="min-w-0">
                      <figcaption className="text-fg-muted">
                        {t("search-replace-before")}
                      </figcaption>
                      <pre
                        data-zone="output"
                        tabIndex={0}
                        className="max-h-48 overflow-auto rounded-md bg-bg p-2 font-output"
                      >
                        {edit.before.join("\n")}
                      </pre>
                    </figure>
                    <figure className="min-w-0">
                      <figcaption className="text-fg-muted">{t("search-replace-after")}</figcaption>
                      <pre
                        data-zone="output"
                        tabIndex={0}
                        className="max-h-48 overflow-auto rounded-md bg-bg p-2 font-output"
                      >
                        {edit.after.join("\n")}
                      </pre>
                    </figure>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
    </div>
  );
}
