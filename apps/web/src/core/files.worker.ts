import { Disk, DiskError, errnoOf, normalize, type Stat } from "./disk";
import type { BodyRead, FileCall, Joined, NetCall, ToPage } from "./shared";
import ThreadWorker from "./thread.worker?worker";
import { ERRNO } from "./wasi";

/**
 * Tient les fichiers et crée les threads. Il ne dort jamais : les threads, eux,
 * dorment pendant qu'il travaille pour eux.
 */
export type FilesMessage =
  | { start: Joined; core: MessagePort; mounts: Mount[] }
  | { mount: Mount; reply: MessagePort }
  | { put: string; file: Blob; reply: MessagePort }
  | { get: string; reply: MessagePort };

export interface Mount {
  name: string;
  handle: FileSystemDirectoryHandle;
}

type Opened = NonNullable<Awaited<ReturnType<Disk["open"]>>>;

interface Descriptor {
  path: string;
  /** Absent pour un dossier. */
  file?: Opened;
  position: number;
  append: boolean;
  listing?: { name: string; directory: boolean }[];
}

type FromThread =
  FileCall | { spawn: number; arg: number } | { idle: true } | NetCall | ToPage | BodyRead;

const DIRECTORY = 3;
const REGULAR = 4;
const RIGHT_WRITE = 1n << 6n;
const ALL_RIGHTS = (1n << 30n) - 1n;
const [CREATE, ONLY_DIRECTORY, EXCLUSIVE, TRUNCATE] = [1, 2, 4, 8];
const APPEND = 1;

let disk: Disk;
let joined: Joined;
let core: MessagePort;
/** Descripteur 3 : la racine, seul dossier ouvert d'avance. */
const open = new Map<number, Descriptor>([[3, { path: "/", position: 0, append: false }]]);
let nextFd = 4;
const inodes = new Map<string, bigint>();

const bytes = (at: number, len: number) => new Uint8Array(joined.memory.buffer, at >>> 0, len);
const view = () => new DataView(joined.memory.buffer);
const decoder = new TextDecoder();
const encoder = new TextEncoder();

function inode(path: string): bigint {
  let known = inodes.get(path);
  if (known === undefined) inodes.set(path, (known = BigInt(inodes.size + 1)));
  return known;
}

function descriptor(fd: number): Descriptor {
  const found = open.get(fd);
  if (!found) throw new DiskError(ERRNO.badf);
  return found;
}

function fileOf(fd: number) {
  const found = descriptor(fd);
  if (!found.file) throw new DiskError(ERRNO.isdir);
  return found as Descriptor & { file: Opened };
}

const pathOf = (fd: number, at: number, len: number) =>
  normalize(`${descriptor(fd).path}/${decoder.decode(bytes(at, len).slice())}`);

function writeStat(at: number, path: string, { directory, size, modified }: Stat) {
  bytes(at, 64).fill(0);
  const out = view();
  const time = BigInt(Math.round(modified)) * 1_000_000n;
  out.setBigUint64(at + 8, inode(path), true);
  out.setUint8(at + 16, directory ? DIRECTORY : REGULAR);
  out.setBigUint64(at + 24, 1n, true);
  out.setBigUint64(at + 32, BigInt(size), true);
  for (const offset of [40, 48, 56]) out.setBigUint64(at + offset, time, true);
}

/** Morceaux désignés par une liste `iovec`. */
function* pieces(iovs: number, count: number) {
  for (let i = 0; i < count; i++) {
    const at = view().getUint32(iovs + i * 8, true);
    const len = view().getUint32(iovs + i * 8 + 4, true);
    if (len > 0) yield { at, len };
  }
}

async function read(file: Opened, iovs: number, count: number, at: number) {
  let total = 0;
  for (const piece of pieces(iovs, count)) {
    // Les API du navigateur refusent parfois la mémoire partagée.
    const part = new Uint8Array(piece.len);
    const got = await file.content.read(part, at + total);
    bytes(piece.at, got).set(part.subarray(0, got));
    total += got;
    if (got < piece.len) break;
  }
  return total;
}

function write(file: Opened, iovs: number, count: number, at: number) {
  let total = 0;
  for (const piece of pieces(iovs, count)) {
    disk.write(file, bytes(piece.at, piece.len).slice(), at + total);
    total += piece.len;
  }
  return total;
}

type Call = (...args: number[]) => void | Promise<void>;

/** Les entiers de 64 bits arrivent en `bigint` et deviennent des nombres. */
const calls: Record<string, Call> = {
  fd_prestat_get(fd, at) {
    if (fd !== 3) throw new DiskError(ERRNO.badf);
    view().setUint32(at, 0, true);
    view().setUint32(at + 4, 1, true);
  },
  fd_prestat_dir_name(_fd, at) {
    bytes(at, 1).set(encoder.encode("/"));
  },
  fd_fdstat_get(fd, at) {
    const { file, append } = fd > 2 ? descriptor(fd) : { file: true, append: false };
    bytes(at, 24).fill(0);
    const out = view();
    out.setUint8(at, fd <= 2 ? 2 : file ? REGULAR : DIRECTORY);
    out.setUint16(at + 2, append ? APPEND : 0, true);
    out.setBigUint64(at + 8, ALL_RIGHTS, true);
    out.setBigUint64(at + 16, ALL_RIGHTS, true);
  },
  fd_fdstat_set_flags(fd, flags) {
    descriptor(fd).append = (flags & APPEND) !== 0;
  },
  async fd_close(fd) {
    const { file } = descriptor(fd);
    open.delete(fd);
    if (file) await disk.close(file);
  },
  fd_renumber() {
    throw new DiskError(ERRNO.notsup);
  },
  async fd_read(fd, iovs, count, out) {
    const found = fd === 0 ? null : fileOf(fd);
    const got = found ? await read(found.file, iovs, count, found.position) : 0;
    if (found) found.position += got;
    view().setUint32(out, got, true);
  },
  async fd_pread(fd, iovs, count, at, out) {
    view().setUint32(out, await read(fileOf(fd).file, iovs, count, at), true);
  },
  fd_write(fd, iovs, count, out) {
    const found = fileOf(fd);
    if (found.append) found.position = found.file.content.size();
    const wrote = write(found.file, iovs, count, found.position);
    found.position += wrote;
    view().setUint32(out, wrote, true);
  },
  fd_pwrite(fd, iovs, count, at, out) {
    view().setUint32(out, write(fileOf(fd).file, iovs, count, at), true);
  },
  fd_seek(fd, offset, whence, out) {
    const found = fileOf(fd);
    const base = [0, found.position, found.file.content.size()][whence] ?? 0;
    if (base + offset < 0) throw new DiskError(ERRNO.inval);
    found.position = base + offset;
    view().setBigUint64(out, BigInt(found.position), true);
  },
  fd_tell(fd, out) {
    view().setBigUint64(out, BigInt(fileOf(fd).position), true);
  },
  async fd_sync(fd) {
    await descriptor(fd).file?.content.flush();
  },
  async fd_datasync(fd) {
    await descriptor(fd).file?.content.flush();
  },
  fd_allocate(fd, offset, len) {
    const { file } = fileOf(fd);
    if (offset + len > file.content.size()) disk.truncate(file, offset + len);
  },
  async fd_filestat_get(fd, at) {
    if (fd <= 2) {
      bytes(at, 64).fill(0);
      view().setUint8(at + 16, 2);
      return;
    }
    const { file, path } = descriptor(fd);
    writeStat(
      at,
      path,
      file
        ? { directory: false, size: file.content.size(), modified: file.modified }
        : await disk.stat(path),
    );
  },
  fd_filestat_set_size(fd, size) {
    disk.truncate(fileOf(fd).file, size);
  },
  // Un navigateur ne laisse pas choisir la date d'un fichier.
  fd_filestat_set_times() {},
  /** Un fichier absent reste une erreur : git s'en sert pour savoir s'il a déjà un objet. */
  async path_filestat_set_times(fd, _follow, at, len) {
    await disk.stat(pathOf(fd, at, len));
  },
  async fd_readdir(fd, at, len, cookie, used) {
    const found = descriptor(fd);
    if (cookie === 0 || !found.listing) found.listing = await disk.list(found.path);
    let written = 0;
    for (const [i, entry] of found.listing.entries()) {
      if (i < cookie) continue;
      const name = encoder.encode(entry.name);
      const record = new Uint8Array(24 + name.length);
      const head = new DataView(record.buffer);
      head.setBigUint64(0, BigInt(i + 1), true);
      head.setBigUint64(8, inode(`${found.path === "/" ? "" : found.path}/${entry.name}`), true);
      head.setUint32(16, name.length, true);
      head.setUint8(20, entry.directory ? DIRECTORY : REGULAR);
      record.set(name, 24);
      // Un enregistrement coupé dit à l'appelant de revenir.
      const part = record.subarray(0, len - written);
      bytes(at + written, part.length).set(part);
      written += part.length;
      if (written >= len) break;
    }
    view().setUint32(used, written, true);
  },
  async path_create_directory(fd, at, len) {
    await disk.makeDirectory(pathOf(fd, at, len));
  },
  async path_remove_directory(fd, at, len) {
    await disk.remove(pathOf(fd, at, len), true);
  },
  async path_unlink_file(fd, at, len) {
    await disk.remove(pathOf(fd, at, len), false);
  },
  async path_rename(fd, at, len, toFd, toAt, toLen) {
    await disk.rename(pathOf(fd, at, len), pathOf(toFd, toAt, toLen));
  },
  async path_filestat_get(fd, _follow, at, len, out) {
    const path = pathOf(fd, at, len);
    writeStat(out, path, await disk.stat(path));
  },
  /** Aucun lien dans ces systèmes de fichiers ; `realpath` pose la question. */
  async path_readlink(fd, at, len) {
    await disk.stat(pathOf(fd, at, len));
    throw new DiskError(ERRNO.inval);
  },
  async path_open(fd, _follow, at, len, flags, rights, _inherited, fdflags, out) {
    const path = pathOf(fd, at, len);
    let file: Opened | undefined;
    if (flags & ONLY_DIRECTORY) {
      if (!(await disk.stat(path)).directory) throw new DiskError(ERRNO.notdir);
    } else {
      file =
        (await disk.open(path, {
          write: (BigInt(rights) & RIGHT_WRITE) !== 0n || (flags & (CREATE | TRUNCATE)) !== 0,
          create: (flags & CREATE) !== 0,
          exclusive: (flags & EXCLUSIVE) !== 0,
          truncate: (flags & TRUNCATE) !== 0,
        })) ?? undefined;
    }
    const made = nextFd++;
    open.set(made, { path, file, position: 0, append: (fdflags & APPEND) !== 0 });
    view().setUint32(out, made, true);
  },
};

/** Une opération à la fois : deux threads ne se croisent pas dans un fichier. */
let last: Promise<unknown> = Promise.resolve();
function queue<T>(run: () => T | Promise<T>): Promise<T> {
  const next = last.then(run);
  last = next.catch(() => {});
  return next;
}

function answer({ call, args, done }: FileCall) {
  void queue(async () => {
    let errno: number = ERRNO.success;
    try {
      await calls[call]!(...args.map(Number));
    } catch (error) {
      errno = errnoOf(error);
    }
    Atomics.store(done, 1, errno);
    Atomics.store(done, 0, 1);
    Atomics.notify(done, 0);
  });
}

const idle: Worker[] = [];

function spawn(tid: number, arg: number) {
  let worker = idle.pop();
  if (!worker) {
    const made = new ThreadWorker();
    made.onmessage = ({ data }: MessageEvent<FromThread>) => {
      if ("idle" in data) idle.push(made);
      else receive(data);
    };
    made.postMessage(joined);
    worker = made;
  }
  worker.postMessage({ tid, arg });
}

/** Demande d'un thread ou du cœur. */
function receive(data: Exclude<FromThread, { idle: true }>) {
  if ("args" in data) answer(data);
  else if ("spawn" in data) spawn(data.spawn, data.arg);
  else if ("net" in data) core.postMessage(data);
  else self.postMessage(data);
}

self.onmessage = async ({ data }: MessageEvent<FilesMessage>) => {
  if ("start" in data) {
    joined = data.start;
    const root = await navigator.storage.getDirectory();
    await root.removeEntry("tmp", { recursive: true }).catch(() => {});
    for (const name of ["tmp", "config", "data", "collections"])
      await root.getDirectoryHandle(name, { create: true });
    disk = new Disk(root);
    for (const { name, handle } of data.mounts) disk.mount(name, handle);
    core = data.core;
    core.onmessage = ({ data: call }: MessageEvent<FileCall | { spawn: number; arg: number }>) =>
      receive(call);
    self.postMessage({ started: true });
    return;
  }
  const { reply } = data;
  try {
    if ("mount" in data) {
      disk.mount(data.mount.name, data.mount.handle);
      reply.postMessage({ value: null });
    } else if ("put" in data) {
      const content = new Uint8Array(await data.file.arrayBuffer());
      await queue(async () => {
        const [folder] = [data.put.slice(0, data.put.lastIndexOf("/"))];
        let made = "";
        for (const part of folder.split("/").filter(Boolean)) {
          made += `/${part}`;
          await disk.makeDirectory(made).catch(() => {});
        }
        const file = await disk.open(data.put, {
          write: true,
          create: true,
          exclusive: false,
          truncate: true,
        });
        if (!file) throw new DiskError(ERRNO.isdir);
        disk.write(file, content, 0);
        await disk.close(file);
      });
      reply.postMessage({ value: data.put });
    } else {
      const file = await queue(async () => {
        const folder = await disk.directory(data.get.slice(0, data.get.lastIndexOf("/")));
        return (await folder.getFileHandle(data.get.split("/").at(-1)!)).getFile();
      });
      reply.postMessage({ value: file });
    }
  } catch (error) {
    reply.postMessage({ error: String(error) });
  }
};
