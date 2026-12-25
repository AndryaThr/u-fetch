/** Ce qu'un worker reçoit pour rejoindre le module WASM en cours. */
export interface Joined {
  module: WebAssembly.Module;
  memory: WebAssembly.Memory;
  env: string[];
  /** Relais d'équipe qui joint les API à la place du navigateur. */
  relay: Relay | null;
  /** Numéros du prochain thread et du prochain message, partagés par tous. */
  tids: Int32Array<SharedArrayBuffer>;
}

export interface Relay {
  url: string;
  token: string;
}

/** Appel système confié au worker des fichiers. */
export interface FileCall {
  call: string;
  args: (number | bigint)[];
  /** `[fini, errno]` : l'appelant dort sur la première case. */
  done: Int32Array<SharedArrayBuffer>;
}

/** Demande réseau d'un thread, exécutée par le worker du cœur (`net.ts`). */
export type NetCall =
  | { net: "fetch"; call: number; head: string; body: Uint8Array<ArrayBuffer> }
  | { net: "resume" | "abort"; call: number }
  | { net: "open"; call: number; options: string }
  | { net: "send"; call: number; binary: boolean; data: Uint8Array<ArrayBuffer> }
  | { net: "close"; call: number; code: number; reason: string };

/** Message du cœur pour la page ; `seq` rétablit l'ordre entre threads. */
export interface ToPage {
  seq: number;
  text: string;
}

/** Extrait d'une réponse, demandé par la page sous `body`. */
export interface BodyRead {
  body: number;
  found: boolean;
  size: number;
  data: Uint8Array<ArrayBuffer>;
}

export interface Exports {
  _initialize(): void;
  wasi_thread_start(tid: number, arg: number): void;
  uf_start(): void;
  uf_alloc(len: number): number;
  uf_message(text: number, len: number): void;
  uf_read_body(id: number, path: number, len: number): void;
  uf_fetch_event(call: number, kind: number, data: number, len: number): number;
  uf_socket_event(call: number, kind: number, code: number, data: number, len: number): void;
}

/** Copie d'un bloc de la mémoire partagée, que les API du navigateur refusent. */
export const copy = (memory: WebAssembly.Memory, at: number, len: number) =>
  new Uint8Array(memory.buffer, at >>> 0, len).slice() as Uint8Array<ArrayBuffer>;

const decoder = new TextDecoder();
export const text = (memory: WebAssembly.Memory, at: number, len: number) =>
  decoder.decode(copy(memory, at, len));

/** Dépose des octets dans la mémoire du module, qui en devient propriétaire. */
export function give(memory: WebAssembly.Memory, exports: Exports, data: Uint8Array) {
  const at = exports.uf_alloc(data.length) >>> 0;
  new Uint8Array(memory.buffer).set(data, at);
  return [at, data.length] as const;
}
