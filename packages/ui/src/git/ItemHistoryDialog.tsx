import { useEffect, useState } from "react";
import type { BranchRow, FileVersion, IndexEntry, ItemComparison } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Select } from "../ui/field";
import { ConfirmDialog, ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";
import { ChangeList } from "./Changes";

const LIMIT = 200;
/** Valeur de liste pour la copie de travail : aucune révision n'est vide. */
const WORKING = "";

/** Versions d'un élément : comparer deux commits ou branches, restaurer (plan 36). */
export function ItemHistoryDialog({
  collectionId,
  entry,
  onClose,
}: {
  collectionId: string;
  entry: IndexEntry;
  onClose(): void;
}) {
  const { i18n, transport, language, drafts } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const [versions, setVersions] = useState<readonly FileVersion[]>();
  const [branches, setBranches] = useState<readonly BranchRow[]>([]);
  const [from, setFrom] = useState<string>();
  const [to, setTo] = useState(WORKING);
  const [result, setResult] = useState<ItemComparison>();
  const [restored, setRestored] = useState(0);
  const [confirming, setConfirming] = useState(false);

  useEffect(() => {
    Promise.all([
      transport.itemHistory(collectionId, entry.path, LIMIT),
      transport.gitBranches(collectionId),
    ]).then(([versions, branches]) => {
      setVersions(versions);
      setBranches(branches);
      setFrom(versions[0]?.commit.id);
    }, setError);
  }, [transport, collectionId, entry.path, setError]);

  useEffect(() => {
    if (from === undefined) return;
    let stale = false;
    transport.itemCompare(collectionId, entry.path, from, to || null).then(
      (result) => !stale && setResult(result),
      (error) => !stale && setError(error),
    );
    return () => {
      stale = true;
    };
  }, [transport, collectionId, entry.path, from, to, restored, setError]);

  const label = (revision: string) =>
    versions?.find((version) => version.commit.id === revision)?.commit.short ?? revision;
  const options = (
    <>
      <optgroup label={t("git-history")}>
        {versions?.map(({ commit }) => (
          <option key={commit.id} value={commit.id}>
            {[
              commit.short,
              new Date((commit.date ?? 0) * 1000).toLocaleDateString(language),
              commit.author,
              commit.message,
            ].join(" · ")}
          </option>
        ))}
      </optgroup>
      <optgroup label={t("git-branches")}>
        {branches.map((branch) => (
          <option key={branch.name} value={branch.name}>
            {branch.name}
          </option>
        ))}
      </optgroup>
    </>
  );
  const absent = (revision: string, text?: string | null) =>
    text == null && <p>{t("diff-absent", { name: label(revision) })}</p>;

  return (
    <Dialog
      title={t("git-item-history-title", { name: entry.name })}
      className="w-[min(760px,92vw)]"
      onClose={onClose}
    >
      <ErrorText error={error} />
      {versions?.length === 0 && <p className="text-fg-muted">{t("git-item-history-empty")}</p>}
      {from !== undefined && (
        <>
          <Field label={t("git-item-from")}>
            <Select value={from} onChange={(e) => setFrom(e.target.value)}>
              {options}
            </Select>
          </Field>
          <Field label={t("git-item-to")}>
            <Select value={to} onChange={(e) => setTo(e.target.value)}>
              <option value={WORKING}>{t("git-item-working")}</option>
              {options}
            </Select>
          </Field>
          {result && (
            <section aria-label={t("git-files")} className="min-h-0 flex-1 overflow-auto">
              {result.changes ? (
                <ChangeList changes={result.changes} />
              ) : (
                (result.before == null || result.after == null) && (
                  <>
                    {absent(from, result.before)}
                    {absent(to, result.after)}
                  </>
                )
              )}
              {!result.changes && result.before != null && result.after != null && (
                <p className="text-fg-muted">{t("diff-unreadable")}</p>
              )}
            </section>
          )}
        </>
      )}
      <DialogActions>
        {from !== undefined && (
          <Button disabled={busy || result?.before == null} onClick={() => setConfirming(true)}>
            {t("git-item-restore")}
          </Button>
        )}
        <Button onClick={onClose}>{t("diagnostics-close")}</Button>
      </DialogActions>
      {confirming && from !== undefined && (
        <ConfirmDialog
          title={t("git-item-restore")}
          confirm={t("git-item-restore-confirm")}
          onClose={() => setConfirming(false)}
          onConfirm={() =>
            void run(async () => {
              await transport.itemRestore(collectionId, entry.path, from);
              drafts.reload(collectionId, entry.id);
              setRestored((count) => count + 1);
            })
          }
        >
          {t("git-item-restore-warning", { id: label(from) })}
        </ConfirmDialog>
      )}
    </Dialog>
  );
}
