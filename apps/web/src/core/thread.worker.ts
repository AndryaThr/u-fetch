import { ufImports } from "./imports";
import type { Exports, Joined } from "./shared";
import { wasi } from "./wasi";

let run: (tid: number, arg: number) => void;

/** Premier message : le module à rejoindre. Les suivants : un thread à exécuter. */
self.onmessage = async ({ data }: MessageEvent<Joined | { tid: number; arg: number }>) => {
  if ("module" in data) {
    const uf = ufImports(
      data.memory,
      data.tids,
      (net) => self.postMessage(net),
      (page) => self.postMessage(page),
    );
    const instance = WebAssembly.instantiate(data.module, wasi(data, self, uf));
    const exports = instance.then((ready) => ready.exports as unknown as Exports);
    run = (tid, arg) => {
      void exports.then((ready) => {
        try {
          ready.wasi_thread_start(tid, arg);
        } finally {
          self.postMessage({ idle: true });
        }
      });
    };
  } else run(data.tid, data.arg);
};
