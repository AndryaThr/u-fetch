import { copy, text, type BodyRead, type NetCall, type ToPage } from "./shared";

/**
 * Imports `uf` du module (`uf-exec/src/web.rs`, `uf-core-wasm`). Chaque bloc est
 * copié avant le retour : le module en reprend aussitôt la mémoire.
 */
export function ufImports(
  memory: WebAssembly.Memory,
  counters: Int32Array<SharedArrayBuffer>,
  net: (call: NetCall) => void,
  page: (message: ToPage | BodyRead) => void,
): WebAssembly.ModuleImports {
  return {
    message: (at: number, len: number) =>
      page({ seq: Atomics.add(counters, 1, 1), text: text(memory, at, len) }),
    body: (id: number, found: number, size: number, at: number, len: number) =>
      page({ body: id, found: found !== 0, size, data: copy(memory, at, len) }),
    fetch: (call: number, head: number, headLen: number, body: number, bodyLen: number) =>
      net({
        net: "fetch",
        call,
        head: text(memory, head, headLen),
        body: copy(memory, body, bodyLen),
      }),
    fetch_resume: (call: number) => net({ net: "resume", call }),
    fetch_abort: (call: number) => net({ net: "abort", call }),
    socket_open: (call: number, at: number, len: number) =>
      net({ net: "open", call, options: text(memory, at, len) }),
    socket_send: (call: number, binary: number, at: number, len: number) =>
      net({ net: "send", call, binary: binary !== 0, data: copy(memory, at, len) }),
    socket_close: (call: number, code: number, at: number, len: number) =>
      net({ net: "close", call, code, reason: text(memory, at, len) }),
  };
}
