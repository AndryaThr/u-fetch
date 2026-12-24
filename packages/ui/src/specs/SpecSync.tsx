import { useCallback, useEffect, useState } from "react";
import type { SpecChange, SpecUpdate } from "../bindings";
import { ConvertNotes } from "../collections/ConvertNotes";
import { useApp } from "../context";
import { ChangeList } from "../git/Changes";
import { Button } from "../ui/button";
import { Method } from "../ui/method";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";

const COLOR = { added: "text-success", removed: "text-danger", modified: "text-warning" };

/** Écarts dans les deux sens entre un dossier et sa spécification (plan 53). */
export function SpecSync({
  collectionId,
  folder,
  onWritten,
}: {
  collectionId: string;
  /** `null` : la collection entière. */
  folder: string | null;
  /** La spécification vient d'être réécrite. */
  onWritten(): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const [changes, setChanges] = useState<readonly SpecChange[]>();
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [update, setUpdate] = useState<SpecUpdate>();
  const [status, setStatus] = useState("");

  const show = useCallback((next: readonly SpecChange[]) => {
    setChanges(next);
    setChosen(new Set(next.filter((change) => change.suggested).map((change) => change.key)));
  }, []);
  const load = async () => show(await transport.specSyncPreview(collectionId, folder));
  useEffect(() => {
    transport.specSyncPreview(collectionId, folder).then(show).catch(setError);
  }, [transport, collectionId, folder, show, setError]);

  const toggle = (key: string) =>
    setChosen((keys) => {
      const next = new Set(keys);
      if (!next.delete(key)) next.add(key);
      return next;
    });

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto">
      <ErrorText error={error} />
      <section className="flex flex-col gap-2">
        <h3 className="font-semibold">{t("spec-to-collection")}</h3>
        <p className="text-fg-muted">{t("spec-to-collection-hint")}</p>
        {changes?.length === 0 && <p>{t("spec-in-sync")}</p>}
        <ul aria-label={t("spec-changes")} className="flex flex-col gap-1">
          {changes?.map((change) => (
            <li key={change.key} className="rounded-md border border-border p-2">
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="checkbox"
                  checked={chosen.has(change.key)}
                  onChange={() => toggle(change.key)}
                />
                <span className={COLOR[change.kind]}>{t(`diff-${change.kind}`)}</span>
                <Method method={change.method} />
                <span className="truncate">{change.route}</span>
                <span className="truncate text-fg-muted">{change.name}</span>
              </label>
              {change.kind === "added" && !change.suggested && (
                <p className="pl-6 text-fg-muted">{t("spec-deleted-here")}</p>
              )}
              {change.fields.length > 0 && (
                <div className="pl-6">
                  <ChangeList changes={change.fields} />
                </div>
              )}
              {change.kept.length > 0 && (
                <div className="pl-6">
                  <p className="text-warning">{t("spec-kept")}</p>
                  <ChangeList changes={change.kept} />
                </div>
              )}
            </li>
          ))}
        </ul>
        <div className="flex items-center gap-3">
          <Button
            variant="primary"
            disabled={busy || !changes?.length}
            onClick={() =>
              void run(async () => {
                const done = await transport.specSyncApply(collectionId, folder, [...chosen]);
                setStatus(t("spec-applied", { ...done }));
                await load();
              })
            }
          >
            {t("spec-apply", { count: chosen.size })}
          </Button>
          <p role="status">{status}</p>
        </div>
      </section>
      <section className="flex flex-col gap-2">
        <h3 className="font-semibold">{t("spec-from-collection")}</h3>
        <p className="text-fg-muted">{t("spec-from-collection-hint")}</p>
        <div>
          <Button
            disabled={busy}
            onClick={() =>
              void run(async () => setUpdate(await transport.specUpdate(collectionId, folder)))
            }
          >
            {t("spec-compare")}
          </Button>
        </div>
        {update && (
          <>
            {update.changes.length === 0 ? (
              <p>{t("spec-up-to-date")}</p>
            ) : (
              <ChangeList changes={update.changes} />
            )}
            <ConvertNotes approximations={[]} ignored={update.ignored} />
            {update.changes.length > 0 && (
              <div>
                <Button
                  variant="primary"
                  disabled={busy}
                  onClick={() =>
                    void run(async () => {
                      await transport.specSave(collectionId, update.path, update.text);
                      setUpdate(undefined);
                      setStatus(t("spec-written", { path: update.path }));
                      onWritten();
                      await load();
                    })
                  }
                >
                  {t("spec-write", { path: update.path })}
                </Button>
              </div>
            )}
          </>
        )}
      </section>
    </div>
  );
}
