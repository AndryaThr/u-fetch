import { useState } from "react";
import type { ImportApplied, ImportSummary } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input, Textarea } from "../ui/field";
import { Method } from "../ui/method";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";
import { ConvertNotes } from "./ConvertNotes";

/** Nœuds affichés dans l'aperçu (le reste est compté). */
const MAX_NODES = 200;

/**
 * Import (plans 22 et 35) : fichier, URL ou texte collé, puis aperçu, puis écriture dans
 * une nouvelle collection ou dans `collectionId`.
 */
export function ImportDialog({
  collectionId,
  initial,
  onDone,
  onClose,
}: {
  collectionId?: string;
  /** Aperçu déjà prêt (capture) : le choix de la source est passé. */
  initial?: ImportSummary;
  onDone(applied: ImportApplied): void;
  onClose(): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, run } = useTask();
  const [url, setUrl] = useState("");
  const [text, setText] = useState("");
  const [summary, setSummary] = useState<ImportSummary | undefined>(initial);
  const [into, setInto] = useState(collectionId !== undefined);

  const preview = (load: () => Promise<ImportSummary | null>) =>
    run(async () => {
      const loaded = await load();
      if (loaded) setSummary(loaded);
    });
  return (
    <Dialog title={t("import-title")} className="w-[min(680px,92vw)]" onClose={onClose}>
      <div className="flex min-h-0 flex-col gap-3 overflow-auto">
        {summary ? (
          <>
            <Preview summary={summary} />
            {summary.missing.length > 0 && (
              <div className="flex flex-col items-start gap-1.5">
                <p>{t("import-missing")}</p>
                <ul className="list-disc pl-5 break-all select-text">
                  {summary.missing.map((address) => (
                    <li key={address}>{address}</li>
                  ))}
                </ul>
                <Button disabled={busy} onClick={() => void preview(transport.importFetch)}>
                  {t("import-fetch")}
                </Button>
              </div>
            )}
          </>
        ) : (
          <>
            <Button
              variant="primary"
              className="self-start"
              disabled={busy}
              onClick={() => void preview(transport.importPickFile)}
            >
              {t("import-source-file")}
            </Button>
            <form
              className="flex items-end gap-2"
              onSubmit={(e) => {
                e.preventDefault();
                void preview(() => transport.importUrl(url.trim()));
              }}
            >
              <label className="flex min-w-0 flex-1 flex-col gap-1">
                {t("import-source-url")}
                <Input type="url" value={url} onChange={(e) => setUrl(e.target.value)} />
              </label>
              <Button type="submit" disabled={busy || !url.trim()}>
                {t("import-download")}
              </Button>
            </form>
            <form
              className="flex flex-col gap-2"
              onSubmit={(e) => {
                e.preventDefault();
                void preview(() => transport.importText("paste", text));
              }}
            >
              <label className="flex flex-col gap-1">
                {t("import-source-paste")}
                <Textarea
                  rows={6}
                  className="font-editor"
                  value={text}
                  onChange={(e) => setText(e.target.value)}
                />
              </label>
              <Button type="submit" className="self-start" disabled={busy || !text.trim()}>
                {t("import-preview")}
              </Button>
            </form>
          </>
        )}
        {summary && collectionId && (
          <fieldset className="flex flex-col gap-1.5">
            <legend className="mb-1 font-semibold">{t("import-target")}</legend>
            {([true, false] as const).map((value) => (
              <label key={String(value)} className="flex items-center gap-2">
                <input
                  type="radio"
                  name="import-target"
                  checked={into === value}
                  onChange={() => setInto(value)}
                />
                {t(value ? "import-target-into" : "import-target-new")}
              </label>
            ))}
          </fieldset>
        )}
      </div>
      <ErrorText error={error} />
      <DialogActions>
        <Button onClick={onClose}>{t("import-cancel")}</Button>
        {summary && (
          <>
            {!initial && <Button onClick={() => setSummary(undefined)}>{t("import-back")}</Button>}
            <Button
              variant="primary"
              disabled={busy}
              onClick={() =>
                void run(async () =>
                  onDone(
                    await transport.importApply(into && collectionId ? collectionId : null, null),
                  ),
                )
              }
            >
              {t("import-apply")}
            </Button>
          </>
        )}
      </DialogActions>
    </Dialog>
  );
}

function Preview({ summary }: { summary: ImportSummary }) {
  const { t } = useApp().i18n;
  const { nodes, environments, automations, files, secrets, approximations, ignored } = summary;
  const format = t(`convert-format-${summary.format}`);
  return (
    <>
      <p>
        <strong>{summary.name}</strong> — {t("import-format", { format })}
      </p>
      <p role="status" className="text-fg-muted">
        {t("import-summary", {
          requests: summary.requests,
          environments: environments.length,
          files: files.length,
        })}
      </p>
      {summary.collections > 1 && (
        <p>{t("import-summary-collections", { count: summary.collections })}</p>
      )}
      {nodes.length > 0 && (
        <ul
          aria-label={t("import-tree")}
          className="max-h-64 shrink-0 overflow-auto rounded-md border border-border bg-bg p-2"
        >
          {nodes.slice(0, MAX_NODES).map((node, index) => (
            <li
              key={index}
              className="flex items-center gap-2 py-0.5"
              style={{ paddingLeft: node.depth * 16 }}
            >
              {node.method && <Method method={node.method} className="w-10" />}
              <span className="truncate">{node.name}</span>
            </li>
          ))}
        </ul>
      )}
      {nodes.length > MAX_NODES && (
        <p className="text-fg-muted">{t("import-more", { count: nodes.length - MAX_NODES })}</p>
      )}
      {environments.length > 0 && (
        <p>{t("import-environments", { names: environments.join(", ") })}</p>
      )}
      {automations.length > 0 && (
        <p>{t("import-automations", { names: automations.join(", ") })}</p>
      )}
      {files.length > 0 && <p>{t("import-files", { names: files.join(", ") })}</p>}
      {secrets > 0 && <p className="text-fg-muted">{t("import-secrets", { count: secrets })}</p>}
      <ConvertNotes approximations={approximations} ignored={ignored} />
    </>
  );
}
