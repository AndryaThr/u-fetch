import { useEffect, useState } from "react";
import type { Specs } from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import { useTask } from "../ui/useTask";
import SpecEditor from "./SpecEditor";
import { SpecSync } from "./SpecSync";

/** Valeur de la liste pour la collection entière ; un dossier a son chemin. */
const COLLECTION = "collection";

/** Spécifications de la collection : édition, lien et synchronisation (plan 53). */
export default function SpecDialog({
  collectionId,
  onClose,
}: {
  collectionId: string;
  onClose(): void;
}) {
  const { i18n, transport, trees } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const folders = useSignal(trees.get(collectionId).entries).filter((e) => e.kind === "folder");
  const [specs, setSpecs] = useState<Specs>();
  const [file, setFile] = useState({ path: "", saved: "", text: "" });
  const { path, saved, text } = file;

  const open = async (next: string) => {
    const content = await transport.specRead(collectionId, next);
    setFile({ path: next, saved: content, text: content });
  };
  const refresh = async () => setSpecs(await transport.specList(collectionId));
  useEffect(() => {
    transport
      .specList(collectionId)
      .then(async (found) => {
        const first = found.links.find((link) => !link.missing)?.path ?? found.files[0]?.path;
        if (first) {
          const content = await transport.specRead(collectionId, first);
          setFile({ path: first, saved: content, text: content });
        }
        setSpecs(found);
      })
      .catch(setError);
  }, [transport, collectionId, setError]);

  const link = specs?.links.find((one) => one.path === path);
  const format = specs?.files.find((one) => one.path === path)?.format;
  const place = link ? (link.folder ?? COLLECTION) : "";
  const relink = (next: string) =>
    run(async () => {
      if (link) await transport.specLink(collectionId, link.folder ?? null, null);
      if (next) {
        await transport.specLink(collectionId, next === COLLECTION ? null : next, path);
      }
      await refresh();
    });
  const dirty = text !== saved;
  const missing = specs?.links.filter((one) => one.missing) ?? [];

  return (
    <Dialog
      title={t("spec-title")}
      className="top-[4vh] h-[92vh] max-h-[92vh] w-[min(1280px,96vw)]"
      onClose={onClose}
    >
      <ErrorText error={error} />
      {missing.map((one) => (
        <p key={one.path} className="text-warning">
          {t("spec-missing", { name: one.name, path: one.path })}
        </p>
      ))}
      {specs && !path && (
        <div className="flex flex-col items-start gap-3">
          <p className="text-fg-muted">{t("spec-none")}</p>
          <Button
            variant="primary"
            disabled={busy}
            onClick={() =>
              void run(async () => {
                const fresh = await transport.specUpdate(collectionId, null);
                await transport.specSave(collectionId, fresh.path, fresh.text);
                await transport.specLink(collectionId, null, fresh.path);
                await refresh();
                await open(fresh.path);
              })
            }
          >
            {t("spec-create")}
          </Button>
        </div>
      )}
      {specs && path && (
        <>
          <div className="grid grid-cols-2 gap-4">
            <Field label={t("spec-file")}>
              <Select
                value={path}
                disabled={dirty}
                onChange={(e) => {
                  const next = e.target.value;
                  void run(() => open(next));
                }}
              >
                {specs.files.map((one) => (
                  <option key={one.path} value={one.path}>
                    {[one.path, one.format, one.version].filter(Boolean).join(" ")}
                  </option>
                ))}
              </Select>
            </Field>
            <Field label={t("spec-linked-to")}>
              <Select value={place} disabled={busy} onChange={(e) => void relink(e.target.value)}>
                <option value="">{t("spec-unlinked")}</option>
                <option value={COLLECTION}>{t("spec-whole-collection")}</option>
                {folders.map((folder) => (
                  <option key={folder.path} value={folder.path}>
                    {folder.path.replace(/^collection\/|\/_folder\.yaml$/g, "")}
                  </option>
                ))}
              </Select>
            </Field>
          </div>
          <Tabs defaultValue="edit">
            <TabsList aria-label={t("spec-title")}>
              <TabsTrigger value="edit">{t("spec-tab-edit")}</TabsTrigger>
              {link && format !== "asyncapi" && (
                <TabsTrigger value="sync" disabled={dirty}>
                  {t("spec-tab-sync")}
                </TabsTrigger>
              )}
            </TabsList>
            <TabsContent value="edit" className="flex flex-col gap-2 overflow-hidden pt-2">
              <SpecEditor
                key={path}
                collectionId={collectionId}
                path={path}
                value={text}
                onChange={(next) => setFile((now) => ({ ...now, text: next }))}
              />
            </TabsContent>
            <TabsContent value="sync" className="flex flex-col pt-2">
              {link && (
                <SpecSync
                  key={`${path} ${place}`}
                  collectionId={collectionId}
                  folder={link.folder ?? null}
                  onWritten={() => void run(() => open(path))}
                />
              )}
            </TabsContent>
          </Tabs>
        </>
      )}
      <DialogActions>
        <Button onClick={onClose}>{t("spec-close")}</Button>
        {path && (
          <Button
            variant="primary"
            disabled={busy || !dirty}
            onClick={() =>
              void run(async () => {
                await transport.specSave(collectionId, path, text);
                setFile((now) => ({ ...now, saved: text }));
                await refresh();
              })
            }
          >
            {t("spec-save")}
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}
