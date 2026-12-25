import { ERRNO } from "./wasi";

/** Échec d'une opération, avec le code que WASI attend. */
export class DiskError extends Error {
  constructor(readonly errno: number) {
    super(`errno ${errno}`);
  }
}

export interface Stat {
  directory: boolean;
  size: number;
  /** Millisecondes depuis 1970. */
  modified: number;
}

/** Contenu d'un fichier ouvert, partagé par tous ceux qui l'ont ouvert. */
interface Content {
  size(): number;
  read(into: Uint8Array, at: number): number | Promise<number>;
  write(data: Uint8Array, at: number): void;
  truncate(size: number): void;
  flush(): void | Promise<void>;
  close(): void | Promise<void>;
}

interface Opened {
  content: Content;
  path: string;
  users: number;
  modified: number;
  /** Supprimé pendant qu'il servait : effacé à la fermeture. */
  doomed: boolean;
}

/** `move` : absent des types et de certains navigateurs pour un vrai dossier. */
type Movable = FileSystemFileHandle & {
  move?(parent: FileSystemDirectoryHandle, name: string): Promise<void>;
  createSyncAccessHandle(): Promise<SyncAccess>;
};

/** Délai laissé au navigateur pour fermer les fichiers de la page précédente. */
const HANDOVER = 5_000;

/**
 * Prend un fichier. L'application est seule (verrou de `transport-wasm.ts`) : un fichier
 * pris l'est par la page qu'on vient de recharger, dont les workers s'arrêtent encore.
 * Renoncer ferait croire à un fichier absent, donc à une liste de collections vide.
 */
async function access(handle: Movable): Promise<SyncAccess> {
  for (const end = performance.now() + HANDOVER; ;) {
    try {
      return await handle.createSyncAccessHandle();
    } catch (error) {
      if ((error as Error).name !== "NoModificationAllowedError" || performance.now() > end)
        throw error;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
  }
}

/** Réservé aux workers, donc absent des types d'une page. */
interface SyncAccess {
  getSize(): number;
  read(into: Uint8Array, options: { at: number }): number;
  write(data: Uint8Array, options: { at: number }): number;
  truncate(size: number): void;
  flush(): void;
  close(): void;
}

const NO_SPACE = 51;
const BUSY = 10;
/** Un fichier plus petit est lu d'un coup. */
const WHOLE = 1 << 20;

export function errnoOf(error: unknown): number {
  if (error instanceof DiskError) return error.errno;
  switch (error instanceof Error ? error.name : "") {
    case "NotFoundError":
      return ERRNO.noent;
    case "TypeMismatchError":
      return ERRNO.notdir;
    case "NotAllowedError":
    case "SecurityError":
      return ERRNO.acces;
    case "InvalidModificationError":
      return ERRNO.notempty;
    case "NoModificationAllowedError":
      return BUSY;
    case "QuotaExceededError":
      return NO_SPACE;
    case "TypeError":
      return ERRNO.inval;
    default:
      console.error(error);
      return ERRNO.io;
  }
}

const split = (path: string) => {
  const cut = path.lastIndexOf("/");
  return [path.slice(0, cut) || "/", path.slice(cut + 1)] as const;
};

/** `/a/./b/../c` → `/a/c`. */
export function normalize(path: string): string {
  const parts: string[] = [];
  for (const part of path.split("/")) {
    if (part === "..") parts.pop();
    else if (part && part !== ".") parts.push(part);
  }
  return `/${parts.join("/")}`;
}

/** Lecture seule : rien n'est verrouillé, les gros fichiers sont lus par morceaux. */
async function readOnly(file: File): Promise<Content> {
  const whole = file.size <= WHOLE ? new Uint8Array(await file.arrayBuffer()) : null;
  const denied = () => {
    throw new DiskError(ERRNO.badf);
  };
  return {
    size: () => file.size,
    async read(into, at) {
      const end = Math.min(at + into.length, file.size);
      if (end <= at) return 0;
      into.set(
        whole ? whole.subarray(at, end) : new Uint8Array(await file.slice(at, end).arrayBuffer()),
      );
      return end - at;
    },
    write: denied,
    truncate: denied,
    flush() {},
    close() {},
  };
}

/** Fichier du stockage privé du navigateur, lu et écrit sur place. */
function inPlace(handle: SyncAccess): Content {
  return {
    size: () => handle.getSize(),
    read: (into, at) => handle.read(into, { at }),
    write(data, at) {
      handle.write(data, { at });
    },
    truncate: (size) => handle.truncate(size),
    flush: () => handle.flush(),
    close() {
      handle.flush();
      handle.close();
    },
  };
}

/** Fichier d'un vrai dossier : modifié en mémoire, remplacé d'un coup. */
async function buffered(handle: FileSystemFileHandle): Promise<Content> {
  let data = new Uint8Array(await (await handle.getFile()).arrayBuffer());
  let size = data.length;
  let dirty = false;
  const resize = (next: number) => {
    if (next > data.length) {
      const grown = new Uint8Array(Math.max(next, data.length * 2));
      grown.set(data.subarray(0, size));
      data = grown;
    } else if (next < size) data.fill(0, next, size);
    size = next;
    dirty = true;
  };
  const flush = async () => {
    if (!dirty) return;
    dirty = false;
    const out = await handle.createWritable();
    await out.write(data.slice(0, size));
    await out.close();
  };
  return {
    size: () => size,
    read(into, at) {
      const part = data.subarray(at, Math.min(at + into.length, size));
      into.set(part);
      return part.length;
    },
    write(bytes, at) {
      if (at + bytes.length > size) resize(at + bytes.length);
      data.set(bytes, at);
      dirty = true;
    },
    truncate: resize,
    flush,
    close: flush,
  };
}

/**
 * Les fichiers du cœur : le stockage privé du navigateur à la racine, et les
 * dossiers que l'utilisateur a ouverts sous `/mnt`. Ses opérations sont
 * appelées l'une après l'autre.
 */
export class Disk {
  readonly #root: FileSystemDirectoryHandle;
  readonly #mounts = new Map<string, FileSystemDirectoryHandle>();
  readonly #directories = new Map<string, FileSystemDirectoryHandle>();
  readonly #opened = new Map<string, Opened>();

  constructor(root: FileSystemDirectoryHandle) {
    this.#root = root;
  }

  mount(name: string, handle: FileSystemDirectoryHandle) {
    this.#mounts.set(name, handle);
    this.#forget(`/mnt/${name}`);
  }

  #forget(path: string) {
    for (const known of this.#directories.keys())
      if (known === path || known.startsWith(`${path}/`)) this.#directories.delete(known);
  }

  async directory(path: string): Promise<FileSystemDirectoryHandle> {
    if (path === "/") return this.#root;
    const known = this.#directories.get(path);
    if (known) return known;
    const [parent, name] = split(path);
    let handle: FileSystemDirectoryHandle | undefined;
    if (parent === "/mnt") handle = this.#mounts.get(name);
    else handle = await (await this.directory(parent)).getDirectoryHandle(name);
    if (!handle) throw new DiskError(ERRNO.noent);
    this.#directories.set(path, handle);
    return handle;
  }

  /** Fichier ou dossier ; `null` s'il n'existe pas. */
  async #find(path: string): Promise<FileSystemHandle | null> {
    if (path === "/" || path === "/mnt" || split(path)[0] === "/mnt") {
      if (path === "/mnt") return this.#root;
      return await this.directory(path).catch(() => null);
    }
    const [parent, name] = split(path);
    try {
      const directory = await this.directory(parent);
      try {
        return await directory.getFileHandle(name);
      } catch (error) {
        if ((error as Error).name !== "TypeMismatchError") throw error;
        return await directory.getDirectoryHandle(name);
      }
    } catch (error) {
      if (error instanceof DiskError && error.errno === ERRNO.noent) return null;
      if ((error as Error).name !== "NotFoundError") throw error;
      // Un dossier retiré hors de l'application.
      this.#forget(parent);
      return null;
    }
  }

  async stat(path: string): Promise<Stat> {
    const opened = this.#opened.get(path);
    if (opened && !opened.doomed)
      return { directory: false, size: opened.content.size(), modified: opened.modified };
    const handle = await this.#find(path);
    if (!handle) throw new DiskError(ERRNO.noent);
    if (handle.kind === "directory") return { directory: true, size: 0, modified: 0 };
    const file = await (handle as FileSystemFileHandle).getFile();
    return { directory: false, size: file.size, modified: file.lastModified };
  }

  async list(path: string): Promise<{ name: string; directory: boolean }[]> {
    if (path === "/mnt") return [...this.#mounts.keys()].map((name) => ({ name, directory: true }));
    const entries = [];
    for await (const [name, handle] of (await this.directory(path)).entries())
      entries.push({ name, directory: handle.kind === "directory" });
    if (path === "/" && this.#mounts.size > 0) entries.push({ name: "mnt", directory: true });
    return entries;
  }

  async makeDirectory(path: string) {
    if (await this.#find(path)) throw new DiskError(ERRNO.exist);
    const [parent, name] = split(path);
    const made = await (await this.directory(parent)).getDirectoryHandle(name, { create: true });
    this.#directories.set(path, made);
  }

  /** Fichier du disque ; `null` : un dossier. */
  async open(
    path: string,
    options: { write: boolean; create: boolean; exclusive: boolean; truncate: boolean },
  ): Promise<Opened | null> {
    const current = this.#opened.get(path);
    if (current && !current.doomed) {
      if (options.exclusive) throw new DiskError(ERRNO.exist);
      current.users++;
      if (options.truncate) this.truncate(current, 0);
      return current;
    }
    const found = await this.#find(path);
    if (found?.kind === "directory") return null;
    if (found && options.exclusive) throw new DiskError(ERRNO.exist);
    if (!found && !options.create) throw new DiskError(ERRNO.noent);
    const [parent, name] = split(path);
    const handle =
      (found as FileSystemFileHandle | null) ??
      (await (await this.directory(parent)).getFileHandle(name, { create: true }));
    let content: Content;
    if (!options.write) {
      const file = await handle.getFile();
      // Pas partagé : ceux qui écriront auront leur propre contenu.
      return {
        content: await readOnly(file),
        path,
        users: 1,
        modified: file.lastModified,
        doomed: false,
      };
    }
    if (path.startsWith("/mnt/")) content = await buffered(handle);
    else content = inPlace(await access(handle as Movable));
    const opened = { content, path, users: 1, modified: Date.now(), doomed: false };
    this.#opened.set(path, opened);
    if (options.truncate) this.truncate(opened, 0);
    return opened;
  }

  truncate(file: Opened, size: number) {
    file.content.truncate(size);
    file.modified = Date.now();
  }

  write(file: Opened, data: Uint8Array, at: number) {
    file.content.write(data, at);
    file.modified = Date.now();
  }

  async close(file: Opened) {
    if (--file.users > 0) return;
    await file.content.close();
    if (this.#opened.get(file.path) === file) this.#opened.delete(file.path);
    if (file.doomed) await this.#erase(file.path);
  }

  async #erase(path: string) {
    const [parent, name] = split(path);
    await (await this.directory(parent)).removeEntry(name);
  }

  async remove(path: string, directory: boolean) {
    const opened = this.#opened.get(path);
    if (opened && !directory) {
      opened.doomed = true;
      return;
    }
    const found = await this.#find(path);
    if (!found) throw new DiskError(ERRNO.noent);
    if (directory !== (found.kind === "directory"))
      throw new DiskError(directory ? ERRNO.notdir : ERRNO.isdir);
    this.#forget(path);
    await this.#erase(path);
  }

  async rename(from: string, to: string) {
    const source = await this.#find(from);
    if (!source) throw new DiskError(ERRNO.noent);
    if (from === to) return;
    if (to.startsWith(`${from}/`)) throw new DiskError(ERRNO.inval);
    // Encore ouvert : son contenu est mis à l'abri avant de changer de nom.
    await this.#opened.get(from)?.content.flush();
    if (this.#opened.has(to) || this.#opened.has(from)) throw new DiskError(BUSY);
    const [parent, name] = split(to);
    const directory = await this.directory(parent);
    if (source.kind === "directory") {
      await copyTree(
        source as FileSystemDirectoryHandle,
        await directory.getDirectoryHandle(name, { create: true }),
      );
      this.#forget(from);
      const [old, oldName] = split(from);
      await (await this.directory(old)).removeEntry(oldName, { recursive: true });
      return;
    }
    const file = source as Movable;
    if (!from.startsWith("/mnt/") && !to.startsWith("/mnt/") && file.move) {
      try {
        await file.move(directory, name);
        return;
      } catch {
        // Cible existante refusée par certains navigateurs : copie.
      }
    }
    await copyFile(file, directory, name);
    await this.#erase(from);
  }
}

async function copyFile(
  from: FileSystemFileHandle,
  directory: FileSystemDirectoryHandle,
  name: string,
) {
  const out = await (await directory.getFileHandle(name, { create: true })).createWritable();
  await (await from.getFile()).stream().pipeTo(out);
}

async function copyTree(from: FileSystemDirectoryHandle, to: FileSystemDirectoryHandle) {
  for await (const [name, handle] of from.entries()) {
    if (handle.kind === "directory")
      await copyTree(
        handle as FileSystemDirectoryHandle,
        await to.getDirectoryHandle(name, { create: true }),
      );
    else await copyFile(handle as FileSystemFileHandle, to, name);
  }
}
