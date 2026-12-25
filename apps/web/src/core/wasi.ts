import { copy, type FileCall, type Joined } from "./shared";

/** Codes d'erreur WASI (`errno`) utilisés ici. */
export const ERRNO = {
  success: 0,
  acces: 2,
  again: 6,
  badf: 8,
  exist: 20,
  inval: 28,
  io: 29,
  isdir: 31,
  noent: 44,
  nosys: 52,
  notdir: 54,
  notempty: 55,
  notsup: 58,
  perm: 63,
  spipe: 70,
} as const;

/** Appels traités par le worker des fichiers (`files.ts`). */
const FILE_CALLS = [
  "fd_allocate",
  "fd_close",
  "fd_datasync",
  "fd_fdstat_get",
  "fd_fdstat_set_flags",
  "fd_filestat_get",
  "fd_filestat_set_size",
  "fd_filestat_set_times",
  "fd_pread",
  "fd_prestat_dir_name",
  "fd_prestat_get",
  "fd_pwrite",
  "fd_read",
  "fd_readdir",
  "fd_renumber",
  "fd_seek",
  "fd_sync",
  "fd_tell",
  "path_create_directory",
  "path_filestat_get",
  "path_filestat_set_times",
  "path_open",
  "path_readlink",
  "path_remove_directory",
  "path_rename",
  "path_unlink_file",
] as const;

/** Sans équivalent dans un navigateur. */
const MISSING = [
  "path_link",
  "path_symlink",
  "proc_raise",
  "sock_accept",
  "sock_recv",
  "sock_send",
  "sock_shutdown",
];

export class Exit extends Error {}

/**
 * Imports WASI d'un worker. Les fichiers appartiennent à un autre worker, qui
 * lit et écrit directement la mémoire partagée : l'appelant dort en attendant.
 */
export function wasi(
  { memory, env, tids }: Omit<Joined, "module">,
  files: { postMessage(message: unknown): void },
  uf: WebAssembly.ModuleImports,
): WebAssembly.Imports {
  const done = new Int32Array(new SharedArrayBuffer(8));
  const pause = new Int32Array(new SharedArrayBuffer(4));
  const view = () => new DataView(memory.buffer);
  const vars = env.map((entry) => new TextEncoder().encode(`${entry}\0`));
  const output = new Map<number, string>();
  const decoder = new TextDecoder();

  const calls: Record<string, (...args: never[]) => number | void> = {
    fd_write(fd: number, iovs: number, count: number, written: number) {
      if (fd > 2) return file("fd_write", fd, iovs, count, written);
      const memoryView = view();
      let size = 0;
      let line = output.get(fd) ?? "";
      for (let i = 0; i < count; i++) {
        const at = memoryView.getUint32(iovs + i * 8, true);
        const len = memoryView.getUint32(iovs + i * 8 + 4, true);
        line += decoder.decode(copy(memory, at, len));
        size += len;
      }
      const lines = line.split("\n");
      output.set(fd, lines.pop() ?? "");
      for (const whole of lines) console[fd === 2 ? "error" : "log"](whole);
      memoryView.setUint32(written, size, true);
      return ERRNO.success;
    },
    fd_advise: () => ERRNO.success,
    clock_time_get(id: number, _precision: bigint, at: number) {
      // L'horloge monotone est commune aux workers, qui n'ont pas démarré ensemble.
      const ms = performance.timeOrigin + performance.now();
      const time = id === 0 ? BigInt(Date.now()) * 1_000_000n : BigInt(Math.round(ms * 1e6));
      view().setBigUint64(at, time, true);
      return ERRNO.success;
    },
    clock_res_get(_id: number, at: number) {
      view().setBigUint64(at, 1_000_000n, true);
      return ERRNO.success;
    },
    random_get(at: number, len: number) {
      const bytes = new Uint8Array(len);
      for (let i = 0; i < len; i += 65_536) crypto.getRandomValues(bytes.subarray(i, i + 65_536));
      new Uint8Array(memory.buffer).set(bytes, at >>> 0);
      return ERRNO.success;
    },
    environ_sizes_get(count: number, size: number) {
      view().setUint32(count, vars.length, true);
      view().setUint32(
        size,
        vars.reduce((sum, entry) => sum + entry.length, 0),
        true,
      );
      return ERRNO.success;
    },
    environ_get(list: number, at: number) {
      for (const [i, entry] of vars.entries()) {
        view().setUint32(list + i * 4, at, true);
        new Uint8Array(memory.buffer).set(entry, at >>> 0);
        at += entry.length;
      }
      return ERRNO.success;
    },
    args_sizes_get(count: number, size: number) {
      view().setUint32(count, 0, true);
      view().setUint32(size, 0, true);
      return ERRNO.success;
    },
    args_get: () => ERRNO.success,
    sched_yield: () => ERRNO.success,
    proc_exit(code: number) {
      throw new Exit(`exit ${code}`);
    },
    /** Seules les attentes d'une horloge existent : aucun descripteur ne bloque. */
    poll_oneoff(subscriptions: number, events: number, count: number, ready: number) {
      const memoryView = view();
      let wait = Infinity;
      for (let i = 0; i < count; i++) {
        const at = subscriptions + i * 48;
        if (memoryView.getUint8(at + 8) !== 0) wait = 0;
        else {
          let nanos = memoryView.getBigUint64(at + 24, true);
          if (memoryView.getUint16(at + 40, true) & 1) {
            const now = memoryView.getUint32(at + 16, true)
              ? performance.timeOrigin + performance.now()
              : Date.now();
            const left = nanos - BigInt(Math.round(now * 1e6));
            nanos = left > 0n ? left : 0n;
          }
          wait = Math.min(wait, Number(nanos) / 1e6);
        }
      }
      if (wait > 0) Atomics.wait(pause, 0, 0, wait);
      for (let i = 0; i < count; i++) {
        const event = events + i * 32;
        memoryView.setBigUint64(event, memoryView.getBigUint64(subscriptions + i * 48, true), true);
        memoryView.setUint16(event + 8, ERRNO.success, true);
        memoryView.setUint8(event + 10, memoryView.getUint8(subscriptions + i * 48 + 8));
      }
      memoryView.setUint32(ready, count, true);
      return ERRNO.success;
    },
  };

  function file(call: string, ...args: (number | bigint)[]): number {
    Atomics.store(done, 0, 0);
    files.postMessage({ call, args, done } satisfies FileCall);
    Atomics.wait(done, 0, 0);
    return Atomics.load(done, 1);
  }

  const known: Record<string, (...args: never[]) => number | void> = { ...calls };
  for (const call of FILE_CALLS)
    known[call] = (...args: (number | bigint)[]) => file(call, ...args);
  for (const call of MISSING) known[call] = () => ERRNO.nosys;

  return {
    env: { memory },
    wasi_snapshot_preview1: known as unknown as WebAssembly.ModuleImports,
    wasi: {
      "thread-spawn": (arg: number) => {
        const tid = Atomics.add(tids, 0, 1);
        files.postMessage({ spawn: tid, arg });
        return tid;
      },
    },
    uf,
  };
}
