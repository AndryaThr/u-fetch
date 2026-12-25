import { ask, choose, notice } from "./dialogs";
import type { Mount } from "./core/files.worker";

/** Dossiers ouverts par l'utilisateur, gardés d'une visite à l'autre. */
const DATABASE = "u-fetch-folders";
const STORE = "folders";

const promised = <T>(request: IDBRequest<T>) =>
  new Promise<T>((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("IndexedDB"));
  });

async function store(mode: IDBTransactionMode) {
  const opening = indexedDB.open(DATABASE, 1);
  opening.onupgradeneeded = () => opening.result.createObjectStore(STORE);
  return (await promised(opening)).transaction(STORE, mode).objectStore(STORE);
}

/** Absents des types de TypeScript : propres à Chromium. */
type Permitted = FileSystemDirectoryHandle & {
  queryPermission?(options: { mode: "readwrite" }): Promise<PermissionState>;
  requestPermission?(options: { mode: "readwrite" }): Promise<PermissionState>;
};
type Picker = {
  showDirectoryPicker?(options: { mode: "readwrite" }): Promise<FileSystemDirectoryHandle>;
};

/** Dossiers déjà ouverts ; le navigateur redemande parfois l'accord. */
export async function savedMounts(): Promise<Mount[]> {
  const folders = await store("readonly");
  const [names, handles] = await Promise.all([
    promised(folders.getAllKeys()),
    promised(folders.getAll() as IDBRequest<Permitted[]>),
  ]);
  const mounts = handles.map((handle, i) => ({ name: String(names[i]), handle }));
  const mode = { mode: "readwrite" } as const;
  const states = await Promise.all(mounts.map(({ handle }) => handle.queryPermission?.(mode)));
  if (states.includes("prompt")) {
    // Le navigateur n'accepte la demande qu'après un geste.
    await notice("web-folders-title", "web-folders-text", "web-folders-allow");
    for (const { handle } of mounts) await handle.requestPermission?.(mode);
  }
  return mounts;
}

/**
 * Dossier d'une collection : un vrai dossier sous Chromium, partageable avec le
 * bureau, ou un nom dans le stockage du navigateur.
 */
export async function pickFolder(
  refused: string | null,
  mount: (mount: Mount) => Promise<unknown>,
): Promise<string | null> {
  const { showDirectoryPicker } = window as Picker;
  if (showDirectoryPicker && refused === null) {
    const where = await choose("web-place-title", "web-place-text", [
      "web-place-browser",
      "web-place-disk",
    ]);
    if (where === null) return null;
    if (where === 1) {
      const handle = await showDirectoryPicker({ mode: "readwrite" }).catch(() => null);
      return handle && (await addFolder(handle, mount));
    }
  }
  const name = await ask({
    title: "web-place-title",
    text: "web-place-name-text",
    label: "web-place-name",
    action: "web-folder-choose",
    cancel: true,
  });
  const clean = name?.trim().replaceAll(/[/\\:*?"<>|]/g, "_");
  if (!clean) return null;
  const root = await navigator.storage.getDirectory();
  const folder = await root.getDirectoryHandle("collections", { create: true });
  await folder.getDirectoryHandle(clean, { create: true });
  return `/collections/${clean}`;
}

async function addFolder(
  handle: FileSystemDirectoryHandle,
  mount: (mount: Mount) => Promise<unknown>,
) {
  const folders = await store("readonly");
  const names = (await promised(folders.getAllKeys())).map(String);
  const known = await promised(folders.getAll() as IDBRequest<FileSystemDirectoryHandle[]>);
  for (const [i, other] of known.entries())
    if (await handle.isSameEntry(other)) return `/mnt/${names[i]}`;
  let name = handle.name;
  for (let n = 2; names.includes(name); n++) name = `${handle.name}-${n}`;
  await promised((await store("readwrite")).put(handle, name));
  await mount({ name, handle });
  return `/mnt/${name}`;
}
