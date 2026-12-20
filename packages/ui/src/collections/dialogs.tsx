import { createSignal, createUniqueId, Match, Show, Switch } from "solid-js";
import type { Added, CloneProgress, CollectionInfo, CoreError } from "../bindings";
import { useApp } from "../context";
import { Dialog } from "../shell/Dialog";

/** Champ de dossier : saisie libre ou dialogue natif ; vide = dossier par défaut. */
function FolderField(props: { value: string; onInput(value: string): void; disabled?: boolean }) {
  const { i18n, transport, settings } = useApp();
  const { t } = i18n;
  const id = createUniqueId();
  const fallback = () => settings.get<string>("general.collections.defaultFolder") ?? "";
  return (
    <div class="uf-field">
      <label for={id}>{t("collection-folder")}</label>
      <div class="uf-field-row">
        <input
          id={id}
          value={props.value}
          placeholder={fallback()}
          aria-describedby={`${id}-help`}
          disabled={props.disabled}
          onInput={(e) => props.onInput(e.currentTarget.value)}
        />
        <button
          type="button"
          disabled={props.disabled}
          onClick={async () => {
            const picked = await transport.pickFolder();
            if (picked) props.onInput(picked);
          }}
        >
          {t("collection-browse")}
        </button>
      </div>
      <p id={`${id}-help`} class="uf-muted">
        {t("collection-folder-default", { folder: fallback() })}
      </p>
    </div>
  );
}

function ErrorLine(props: { error?: CoreError }) {
  const { i18n } = useApp();
  return (
    <Show when={props.error}>
      {(error) => (
        <p class="uf-error" role="alert">
          {i18n.error(error())}
        </p>
      )}
    </Show>
  );
}

/** Nouvelle collection : nom et dossier parent. */
export function CreateDialog(props: { onDone(added: Added): void; onClose(): void }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const id = createUniqueId();
  const [name, setName] = createSignal("");
  const [folder, setFolder] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<CoreError>();

  const submit = async (e: SubmitEvent) => {
    e.preventDefault();
    if (!name().trim()) return;
    setBusy(true);
    setError(undefined);
    try {
      props.onDone(await transport.collectionCreate(folder().trim() || null, name().trim()));
    } catch (err) {
      setError(err as CoreError);
      setBusy(false);
    }
  };

  return (
    <Dialog title={t("collection-create-title")} onClose={props.onClose} busy={busy()}>
      <form class="uf-form" onSubmit={submit}>
        <div class="uf-field">
          <label for={id}>{t("collection-name")}</label>
          <input
            id={id}
            required
            value={name()}
            disabled={busy()}
            onInput={(e) => setName(e.currentTarget.value)}
          />
        </div>
        <FolderField value={folder()} onInput={setFolder} disabled={busy()} />
        <ErrorLine error={error()} />
        <div class="uf-dialog-actions">
          <button type="button" onClick={props.onClose} disabled={busy()}>
            {t("collection-cancel")}
          </button>
          <button type="submit" class="uf-primary" disabled={busy() || !name().trim()}>
            {t("collection-create")}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

/** Clone d'un dépôt (HTTPS, SSH, chemin) ; progression et annulation. */
export function CloneDialog(props: { onDone(added: Added): void; onClose(): void }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const id = createUniqueId();
  const [url, setUrl] = createSignal("");
  const [folder, setFolder] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [progress, setProgress] = createSignal<CloneProgress>();
  const [error, setError] = createSignal<CoreError>();

  const submit = async (e: SubmitEvent) => {
    e.preventDefault();
    if (!url().trim()) return;
    setBusy(true);
    setError(undefined);
    setProgress(undefined);
    try {
      props.onDone(
        await transport.collectionClone(url().trim(), folder().trim() || null, setProgress),
      );
    } catch (err) {
      setError(err as CoreError);
      setBusy(false);
    }
  };

  return (
    <Dialog title={t("collection-clone-title")} onClose={props.onClose} busy={busy()}>
      <form class="uf-form" onSubmit={submit}>
        <div class="uf-field">
          <label for={id}>{t("collection-url")}</label>
          <input
            id={id}
            required
            spellcheck={false}
            value={url()}
            disabled={busy()}
            onInput={(e) => setUrl(e.currentTarget.value)}
          />
        </div>
        <FolderField value={folder()} onInput={setFolder} disabled={busy()} />
        <Show when={busy()}>
          <div class="uf-field" role="status">
            <progress
              max="100"
              value={progress()?.percent ?? 0}
              aria-label={t("collection-clone-title")}
            />
            <Show when={progress()}>
              {(p) => (
                <span class="uf-muted">
                  {t("collection-clone-progress", { phase: p().phase, percent: p().percent })}
                </span>
              )}
            </Show>
          </div>
        </Show>
        <ErrorLine error={error()} />
        <div class="uf-dialog-actions">
          <Show
            when={busy()}
            fallback={
              <button type="button" onClick={props.onClose}>
                {t("collection-cancel")}
              </button>
            }
          >
            <button type="button" onClick={() => void transport.collectionCloneCancel()}>
              {t("collection-cancel")}
            </button>
          </Show>
          <button type="submit" class="uf-primary" disabled={busy() || !url().trim()}>
            {t("collections-clone")}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

/**
 * Retrait d'une collection. Supprimer les fichiers demande une seconde
 * confirmation (saisie du nom), avec avertissement si du travail n'est pas poussé.
 */
export function RemoveDialog(props: {
  collection: CollectionInfo;
  onDone(): void;
  onClose(): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const id = createUniqueId();
  const [deleteFiles, setDeleteFiles] = createSignal(false);
  const [step, setStep] = createSignal<"choose" | "confirm">("choose");
  const [unpushed, setUnpushed] = createSignal(false);
  const [typed, setTyped] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<CoreError>();

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError(undefined);
    try {
      await action();
    } catch (err) {
      setError(err as CoreError);
    }
    setBusy(false);
  };

  const first = () =>
    run(async () => {
      if (!deleteFiles()) {
        await transport.collectionRemove(props.collection.id, false);
        props.onDone();
        return;
      }
      setUnpushed(
        !props.collection.missing && (await transport.collectionUnpushed(props.collection.id)),
      );
      setStep("confirm");
    });

  const confirm = () =>
    run(async () => {
      await transport.collectionRemove(props.collection.id, true);
      props.onDone();
    });

  return (
    <Dialog
      title={t("collection-remove-title", { name: props.collection.name })}
      onClose={props.onClose}
      busy={busy()}
    >
      <div class="uf-form">
        <Switch>
          <Match when={step() === "choose"}>
            <label class="uf-check">
              <input
                type="checkbox"
                checked={deleteFiles()}
                onChange={(e) => setDeleteFiles(e.currentTarget.checked)}
              />
              {t("collection-remove-files")}
            </label>
          </Match>
          <Match when={step() === "confirm"}>
            <p class="uf-warning">
              {t("collection-delete-warning", { path: props.collection.path })}
            </p>
            <Show when={unpushed()}>
              <p class="uf-warning" role="alert">
                {t("collection-unpushed-warning")}
              </p>
            </Show>
            <div class="uf-field">
              <label for={id}>{t("collection-type-name", { name: props.collection.name })}</label>
              <input
                id={id}
                value={typed()}
                autocomplete="off"
                onInput={(e) => setTyped(e.currentTarget.value)}
              />
            </div>
          </Match>
        </Switch>
        <ErrorLine error={error()} />
        <div class="uf-dialog-actions">
          <button type="button" onClick={props.onClose} disabled={busy()}>
            {t("collection-cancel")}
          </button>
          <Show
            when={step() === "confirm"}
            fallback={
              <button type="button" class="uf-danger" disabled={busy()} onClick={first}>
                {t("collection-remove-confirm")}
              </button>
            }
          >
            <button
              type="button"
              class="uf-danger"
              disabled={busy() || typed() !== props.collection.name}
              onClick={confirm}
            >
              {t("collection-delete-confirm")}
            </button>
          </Show>
        </div>
      </div>
    </Dialog>
  );
}

/** Couleur, étiquettes et archivage. */
export function EditDialog(props: { collection: CollectionInfo; onDone(): void; onClose(): void }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const id = createUniqueId();
  const [color, setColor] = createSignal(props.collection.color ?? "");
  const [tags, setTags] = createSignal(props.collection.tags.join(", "));
  const [archived, setArchived] = createSignal(props.collection.archived);
  const [error, setError] = createSignal<CoreError>();

  const submit = async (e: SubmitEvent) => {
    e.preventDefault();
    const list = tags()
      .split(",")
      .map((tag) => tag.trim())
      .filter(Boolean);
    try {
      await transport.collectionSet(props.collection.id, color() || null, list, archived());
      props.onDone();
    } catch (err) {
      setError(err as CoreError);
    }
  };

  return (
    <Dialog
      title={t("collection-edit-title", { name: props.collection.name })}
      onClose={props.onClose}
    >
      <form class="uf-form" onSubmit={submit}>
        <div class="uf-field">
          <label for={`${id}-tags`}>{t("collection-tags")}</label>
          <input id={`${id}-tags`} value={tags()} onInput={(e) => setTags(e.currentTarget.value)} />
        </div>
        <div class="uf-field">
          <label for={`${id}-color`}>{t("collection-color")}</label>
          <div class="uf-field-row">
            <input
              id={`${id}-color`}
              type="color"
              value={color() || "#808080"}
              onInput={(e) => setColor(e.currentTarget.value)}
            />
            <button type="button" disabled={!color()} onClick={() => setColor("")}>
              {t("collection-no-color")}
            </button>
          </div>
        </div>
        <label class="uf-check">
          <input
            type="checkbox"
            checked={archived()}
            onChange={(e) => setArchived(e.currentTarget.checked)}
          />
          {t("collection-archive")}
        </label>
        <ErrorLine error={error()} />
        <div class="uf-dialog-actions">
          <button type="button" onClick={props.onClose}>
            {t("collection-cancel")}
          </button>
          <button type="submit" class="uf-primary">
            {t("collection-save")}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
