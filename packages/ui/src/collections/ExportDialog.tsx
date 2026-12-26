import { useEffect, useState } from "react";
import type { ExportWritten, PluginChoice } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";
import { ConvertNotes } from "./ConvertNotes";

/** Formats écrits par le cœur (`EXPORTS` de `uf-convert`). */
const FORMATS = [
  "postman",
  "opencollection",
  "insomnia-v5",
  "hoppscotch",
  "httpie",
  "http-file",
  "openapi",
  "asyncapi",
  "asyncapi-2",
  // Site de documentation (plan 56), pas un format réimportable.
  "html-docs",
] as const;

/** Export d'une collection (plan 35) : format, puis ce que ce format ne garde pas. */
export function ExportDialog({ collectionId, onClose }: { collectionId: string; onClose(): void }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, run } = useTask();
  const [format, setFormat] = useState<string>(FORMATS[0]);
  const [written, setWritten] = useState<ExportWritten>();
  const [plugins, setPlugins] = useState<PluginChoice[]>([]);
  useEffect(() => {
    let live = true;
    if (transport.essential) return;
    transport.pluginExporters(collectionId).then(
      (list) => live && setPlugins(list),
      () => live && setPlugins([]),
    );
    return () => {
      live = false;
    };
  }, [transport, collectionId]);
  return (
    <Dialog title={t("export-title")} className="w-[min(560px,92vw)]" onClose={onClose}>
      <div className="flex min-h-0 flex-col gap-3 overflow-auto">
        <Field label={t("export-format")}>
          <Select
            value={format}
            onChange={(e) => {
              setFormat(e.target.value);
              setWritten(undefined);
            }}
          >
            {FORMATS.map((code) => (
              <option key={code} value={code}>
                {t(`convert-format-${code}`)}
              </option>
            ))}
            {plugins.map(({ code, label }) => (
              <option key={code} value={code}>
                {label}
              </option>
            ))}
          </Select>
        </Field>
        <p className="text-fg-muted">{t("export-hint")}</p>
        <p role="status" className="break-words empty:hidden">
          {written && t("export-done", { path: written.path })}
        </p>
        {written &&
          format !== "html-docs" &&
          written.approximations.length + written.ignored.length === 0 && (
            <p className="text-fg-muted">{t("export-lossless")}</p>
          )}
        {written && <ConvertNotes {...written} />}
      </div>
      <ErrorText error={error} />
      <DialogActions>
        <Button onClick={onClose}>{t("export-close")}</Button>
        <Button
          variant="primary"
          disabled={busy}
          onClick={() =>
            void run(async () => {
              const result = await transport.collectionExport(collectionId, null, format);
              if (result) setWritten(result);
            })
          }
        >
          {t("export-apply")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
