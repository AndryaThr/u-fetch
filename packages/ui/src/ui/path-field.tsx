import {
  useEffect,
  useId,
  useState,
  type ComponentProps,
  type ComponentType,
  type DragEvent,
} from "react";
import type { CoreError, PathCheck } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "./button";
import { cn } from "./cn";
import { Input } from "./field";
import { Menu, MenuItem } from "./menu";
import { ErrorText } from "./notice";

/** Au-delà, un fichier déposé passe par « Parcourir », qui le copie sans le charger. */
const MAX_DROPPED = 32 * 1024 * 1024;
const RECENT_KEY = "recentFolders";
const MAX_RECENT = 8;

const base64 = (file: File) =>
  new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.addEventListener("load", () => resolve((reader.result as string).split(",")[1] ?? ""));
    reader.addEventListener("error", () => reject(new Error(file.name)));
    reader.readAsDataURL(file);
  });

/** Chemin d'un élément déposé, quand l'hôte le donne. */
function droppedPath(data: DataTransfer): string | undefined {
  const uri = data
    .getData("text/uri-list")
    .split(/\r?\n/)
    .find((line) => line.startsWith("file:"));
  if (!uri) return undefined;
  const path = decodeURIComponent(new URL(uri).pathname);
  return /^\/[A-Za-z]:/.test(path) ? path.slice(1) : path;
}

/** Fichier choisi dans un navigateur ; `undefined` si annulé. */
const chooseFile = (extensions: readonly string[]) =>
  new Promise<File | undefined>((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = extensions.map((ext) => `.${ext}`).join(",");
    input.addEventListener("change", () => resolve(input.files?.[0]));
    input.addEventListener("cancel", () => resolve(undefined));
    input.click();
  });

/**
 * Chemin d'un fichier ou d'un dossier : écrit à la main avec complétion, choisi dans la
 * fenêtre du système, ou déposé. Dans une collection, un fichier du dossier s'écrit en
 * relatif et un autre peut y être copié, sauf une clé privée.
 */
export function PathField({
  kind = "file",
  extensions = [],
  collectionId,
  secret = false,
  value,
  onChange,
  as: Field = Input,
  className,
  onBlur,
  ...props
}: Omit<ComponentProps<"input">, "value" | "onChange"> & {
  kind?: "file" | "folder";
  /** Types proposés par la fenêtre du système. */
  extensions?: string[];
  /** Collection à laquelle le fichier appartient. */
  collectionId?: string;
  /** Clé ou certificat : jamais proposé à la copie dans la collection. */
  secret?: boolean;
  value: string;
  /** `picked` : chemin choisi en entier, et non en cours de frappe. */
  onChange(value: string, picked: boolean): void;
  as?: ComponentType<ComponentProps<"input">>;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const listId = useId();
  const [check, setCheck] = useState<{ path: string; found: PathCheck }>();
  const [error, setError] = useState<CoreError>();
  const [over, setOver] = useState(false);
  const [round, setRound] = useState(0);
  const folder = kind === "folder";
  const path = value.trim();
  const readable = path !== "" && !path.includes("{{");

  useEffect(() => {
    if (!readable) return;
    let live = true;
    const timer = setTimeout(
      () =>
        transport.pathCheck(path, collectionId ?? null, folder).then(
          (found) => live && setCheck({ path, found }),
          () => {},
        ),
      200,
    );
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [transport, path, readable, collectionId, folder, round]);
  // La réponse précédente garde ses suggestions pendant la frappe suivante.
  const found = readable && check?.path === path ? check.found : undefined;

  const run = (action: () => Promise<unknown>) => {
    setError(undefined);
    action().catch((reason: CoreError) => setError(reason));
  };
  const accept = async (picked: string) => {
    if (folder) void remember(picked);
    const { relative } = collectionId
      ? await transport.pathCheck(picked, collectionId, folder)
      : { relative: null };
    onChange(relative ?? picked, true);
  };
  const remember = async (picked: string) => {
    const list = await recentFolders(transport);
    const next = [picked, ...list.filter((item) => item !== picked)].slice(0, MAX_RECENT);
    await transport.uiStateSet(RECENT_KEY, JSON.stringify(next));
  };
  /** Seul le contenu est connu : il est copié dans la collection. */
  const takeContent = async (file: File) => {
    if (!collectionId || secret) throw { code: "path-unknown", args: { path: file.name } };
    if (file.size > MAX_DROPPED) throw { code: "path-too-large", args: { path: file.name } };
    onChange(await transport.fileAdoptContent(collectionId, file.name, await base64(file)), true);
  };
  const browse = () =>
    run(async () => {
      if (!transport.native && !folder) {
        const file = await chooseFile(extensions);
        if (file) await takeContent(file);
        return;
      }
      const picked = await (folder ? transport.pickFolder() : transport.pickFile(extensions));
      if (picked) await accept(picked);
    });
  const onDrop = (e: DragEvent) => {
    setOver(false);
    const dropped = droppedPath(e.dataTransfer);
    const file = e.dataTransfer.files[0];
    if (!dropped && !file) return;
    e.preventDefault();
    run(async () => {
      if (dropped) await accept(dropped);
      else await takeContent(file!);
    });
  };

  const outside = found?.exists && collectionId !== undefined && !found.relative;
  const problem =
    found &&
    (!found.exists
      ? t(folder ? "path-folder-missing" : "path-file-missing")
      : folder !== found.folder
        ? t(folder ? "path-not-folder" : "path-not-file")
        : found.readOnly
          ? t("path-read-only")
          : outside
            ? t(secret || found.secret ? "path-outside-secret" : "path-outside")
            : undefined);
  // Un dossier se choisit partout : l'hôte a sa fenêtre, ou l'application demande.
  const canBrowse = folder || transport.native || (collectionId !== undefined && !secret);

  return (
    <span className={cn("flex min-w-0 flex-col gap-1", className)}>
      <span
        className={cn("flex min-w-0 items-center gap-1", over && "rounded-md ring-2 ring-focus")}
        onDragOver={(e) => {
          if (!e.dataTransfer.types.some((type) => type === "Files" || type === "text/uri-list"))
            return;
          e.preventDefault();
          setOver(true);
        }}
        onDragLeave={() => setOver(false)}
        onDrop={onDrop}
      >
        <Field
          {...props}
          className="min-w-0 flex-1"
          list={listId}
          value={value}
          onChange={(e) => onChange(e.target.value, false)}
          onBlur={(e) => {
            // Un chemin complet qui mène dans la collection s'y écrit en relatif.
            if (found?.relative && /^([A-Za-z]:|[/\\~])/.test(path)) onChange(found.relative, true);
            onBlur?.(e);
          }}
        />
        {canBrowse && (
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("path-browse")}
            title={t("path-browse")}
            disabled={props.disabled}
            onClick={browse}
          >
            <Icon name="collection.open" />
          </Button>
        )}
        {folder && (
          <FolderMenu
            disabled={props.disabled}
            openable={transport.native && found?.exists ? found.resolved : undefined}
            onPick={(picked) => onChange(picked, true)}
            onError={setError}
          />
        )}
      </span>
      <datalist id={listId}>
        {readable &&
          check?.found.suggestions.map((suggestion) => (
            <option key={suggestion} value={suggestion} />
          ))}
      </datalist>
      {problem && (
        <span
          role="status"
          className="flex flex-wrap items-center gap-x-2 text-warning [td_&]:px-2"
        >
          {problem}
          {folder && !found.exists && (
            <button
              type="button"
              className="cursor-pointer text-accent underline"
              // Le champ garde le focus : le quitter enregistre, et peut remplacer ce bouton
              // avant la fin du clic.
              onMouseDown={(e) => e.preventDefault()}
              onClick={() =>
                run(async () => {
                  await transport.folderCreate(path);
                  onChange(path, true);
                  setRound((n) => n + 1);
                })
              }
            >
              {t("path-create")}
            </button>
          )}
          {outside && !folder && !secret && !found.secret && (
            <button
              type="button"
              className="cursor-pointer text-accent underline"
              onClick={() =>
                run(async () => onChange(await transport.fileAdopt(collectionId, path), true))
              }
            >
              {t("path-adopt")}
            </button>
          )}
        </span>
      )}
      <ErrorText error={error} />
    </span>
  );
}

async function recentFolders(transport: ReturnType<typeof useApp>["transport"]) {
  try {
    const list: unknown = JSON.parse((await transport.uiStateGet(RECENT_KEY)) ?? "[]");
    return Array.isArray(list) ? list.filter((item) => typeof item === "string") : [];
  } catch {
    return [];
  }
}

/** Dossiers récents, et « Ouvrir dans l'explorateur ». */
function FolderMenu({
  disabled,
  openable,
  onPick,
  onError,
}: {
  disabled?: boolean;
  openable?: string;
  onPick(path: string): void;
  onError(error: CoreError): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [recent, setRecent] = useState<readonly string[]>([]);
  return (
    <Menu
      onOpenChange={(open) => {
        if (open) void recentFolders(transport).then(setRecent);
      }}
      trigger={
        <Button
          variant="ghost"
          size="icon"
          disabled={disabled}
          aria-label={t("path-more")}
          title={t("path-more")}
        >
          <Icon name="action.more" />
        </Button>
      }
    >
      {transport.native && (
        <MenuItem
          disabled={!openable}
          onSelect={() => openable && transport.folderOpen(openable).catch(onError)}
        >
          <Icon name="collection.open" />
          {t("path-open")}
        </MenuItem>
      )}
      {recent.length === 0 && <MenuItem disabled>{t("path-no-recent")}</MenuItem>}
      {recent.map((path) => (
        <MenuItem key={path} onSelect={() => onPick(path)}>
          <Icon name="app.history" />
          {path}
        </MenuItem>
      ))}
    </Menu>
  );
}
