import { useState } from "react";
import type { Added, CloneProgress, CollectionInfo } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";

/** Dossier parent : saisie libre ou dialogue natif ; vide, le dossier par défaut. */
function FolderField({
  value,
  disabled,
  onChange,
}: {
  value: string;
  disabled: boolean;
  onChange(value: string): void;
}) {
  const { i18n, transport, settings } = useApp();
  const { t } = i18n;
  return (
    <div className="flex items-end gap-2">
      <label className="flex min-w-0 flex-1 flex-col gap-1">
        {t("collection-folder")}
        <Input
          disabled={disabled}
          placeholder={t("collection-folder-default", {
            folder: settings.get<string>("general.collections.defaultFolder") ?? "",
          })}
          value={value}
          onChange={(e) => onChange(e.target.value)}
        />
      </label>
      <Button
        disabled={disabled}
        onClick={() =>
          void transport.pickFolder().then((path) => {
            if (path) onChange(path);
          })
        }
      >
        {t("collection-browse")}
      </Button>
    </div>
  );
}

interface AddProps {
  onDone(added: Added): Promise<void>;
  onClose(): void;
}

/** Nouvelle collection : nom et dossier parent. */
export function CreateDialog({ onDone, onClose }: AddProps) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, run } = useTask();
  const [name, setName] = useState("");
  const [folder, setFolder] = useState("");
  return (
    <Dialog title={t("collection-create-title")} onClose={onClose}>
      <form
        className="flex flex-col gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (!name.trim() || busy) return;
          void run(async () =>
            onDone(await transport.collectionCreate(folder.trim() || null, name.trim())),
          );
        }}
      >
        <label className="flex flex-col gap-1">
          {t("collection-name")}
          <Input autoFocus value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <FolderField value={folder} disabled={busy} onChange={setFolder} />
        <ErrorText error={error} />
        <DialogActions>
          <Button onClick={onClose}>{t("collection-cancel")}</Button>
          <Button variant="primary" type="submit" disabled={busy || !name.trim()}>
            {t("collection-create")}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}

/** Clone d'un dépôt (HTTPS, SSH, chemin) ; progression et annulation. */
export function CloneDialog({ onDone, onClose }: AddProps) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, run } = useTask();
  const [url, setUrl] = useState("");
  const [folder, setFolder] = useState("");
  const [progress, setProgress] = useState<CloneProgress>();
  // Pendant le clone, fermer revient à l'annuler ; l'erreur rendue ferme l'attente.
  const cancel = () => (busy ? void transport.collectionCloneCancel() : onClose());
  return (
    <Dialog title={t("collection-clone-title")} onClose={cancel}>
      <form
        className="flex flex-col gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (!url.trim() || busy) return;
          setProgress(undefined);
          void run(async () =>
            onDone(await transport.collectionClone(url.trim(), folder.trim() || null, setProgress)),
          );
        }}
      >
        <label className="flex flex-col gap-1">
          {t("collection-url")}
          <Input autoFocus disabled={busy} value={url} onChange={(e) => setUrl(e.target.value)} />
        </label>
        <FolderField value={folder} disabled={busy} onChange={setFolder} />
        {busy && (
          <div role="status" className="flex flex-col gap-1 text-fg-muted">
            <progress
              className="w-full accent-accent"
              aria-label={t("collection-clone-title")}
              max={100}
              value={progress?.percent ?? 0}
            />
            {progress &&
              t("collection-clone-progress", {
                phase: progress.phase,
                percent: progress.percent,
              })}
          </div>
        )}
        <ErrorText error={error} />
        <DialogActions>
          <Button onClick={cancel}>{t("collection-cancel")}</Button>
          <Button variant="primary" type="submit" disabled={busy || !url.trim()}>
            {t("collections-clone")}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}

interface CollectionProps {
  collection: CollectionInfo;
  onDone(): void;
  onClose(): void;
}

/**
 * Retrait d'une collection. Supprimer les fichiers demande de saisir son nom,
 * avec un avertissement si du travail n'est pas poussé.
 */
export function RemoveDialog({ collection, onDone, onClose }: CollectionProps) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, run } = useTask();
  const [deleteFiles, setDeleteFiles] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [unpushed, setUnpushed] = useState(false);
  const [typed, setTyped] = useState("");

  const remove = (files: boolean) =>
    run(async () => {
      await transport.collectionRemove(collection.id, files);
      onDone();
    });
  const first = () => {
    if (!deleteFiles) return remove(false);
    return run(async () => {
      setUnpushed(!collection.missing && (await transport.collectionUnpushed(collection.id)));
      setConfirming(true);
    });
  };
  return (
    <Dialog title={t("collection-remove-title", { name: collection.name })} onClose={onClose}>
      {confirming ? (
        <>
          <p className="break-all">{t("collection-delete-warning", { path: collection.path })}</p>
          {unpushed && (
            <p role="alert" className="text-warning">
              {t("collection-unpushed-warning")}
            </p>
          )}
          <label className="flex flex-col gap-1">
            {t("collection-type-name", { name: collection.name })}
            <Input autoFocus value={typed} onChange={(e) => setTyped(e.target.value)} />
          </label>
        </>
      ) : (
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            checked={deleteFiles}
            onChange={(e) => setDeleteFiles(e.target.checked)}
          />
          {t("collection-remove-files")}
        </label>
      )}
      <ErrorText error={error} />
      <DialogActions>
        <Button onClick={onClose}>{t("collection-cancel")}</Button>
        {confirming ? (
          <Button
            variant="danger"
            disabled={busy || typed !== collection.name}
            onClick={() => void remove(true)}
          >
            {t("collection-delete-confirm")}
          </Button>
        ) : (
          <Button variant="danger" disabled={busy} onClick={() => void first()}>
            {t("collection-remove-confirm")}
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}

/** Couleur, étiquettes et archivage. */
export function EditDialog({ collection, onDone, onClose }: CollectionProps) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, run } = useTask();
  const [color, setColor] = useState(collection.color ?? "");
  const [tags, setTags] = useState(collection.tags.join(", "));
  const [archived, setArchived] = useState(collection.archived);
  return (
    <Dialog title={t("collection-edit-title", { name: collection.name })} onClose={onClose}>
      <form
        className="flex flex-col gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          const list = tags
            .split(",")
            .map((tag) => tag.trim())
            .filter(Boolean);
          void run(async () => {
            await transport.collectionSet(collection.id, color || null, list, archived);
            onDone();
          });
        }}
      >
        <label className="flex flex-col gap-1">
          {t("collection-tags")}
          <Input value={tags} onChange={(e) => setTags(e.target.value)} />
        </label>
        <div className="flex items-center gap-2">
          <label className="flex flex-1 items-center gap-2">
            {t("collection-color")}
            <input
              type="color"
              className="h-control w-14 cursor-pointer rounded-md border border-border bg-bg"
              value={color || "#808080"}
              onChange={(e) => setColor(e.target.value)}
            />
          </label>
          <Button disabled={!color} onClick={() => setColor("")}>
            {t("collection-no-color")}
          </Button>
        </div>
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            checked={archived}
            onChange={(e) => setArchived(e.target.checked)}
          />
          {t("collection-archive")}
        </label>
        <ErrorText error={error} />
        <DialogActions>
          <Button onClick={onClose}>{t("collection-cancel")}</Button>
          <Button type="submit" variant="primary" disabled={busy}>
            {t("collection-save")}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
