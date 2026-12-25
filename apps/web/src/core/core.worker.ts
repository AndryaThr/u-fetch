import { ufImports } from "./imports";
import { network } from "./net";
import { give, type Exports, type Joined, type NetCall } from "./shared";
import { wasi } from "./wasi";

/** De la page : le module à démarrer, puis ses messages. */
export type CoreMessage =
  { start: Joined; files: MessagePort } | { text: string } | { read: number; path: string };

let memory: WebAssembly.Memory;
let core: Exports;
const encoder = new TextEncoder();

self.onmessage = async ({ data }: MessageEvent<CoreMessage>) => {
  if ("start" in data) {
    const { start, files } = data;
    memory = start.memory;
    const net = network(
      memory,
      () => core,
      start.relay,
      () => self.postMessage({ blocked: true }),
    );
    files.onmessage = ({ data: call }: MessageEvent<NetCall>) => net(call);
    const uf = ufImports(memory, start.tids, net, (message) => self.postMessage(message));
    const instance = await WebAssembly.instantiate(start.module, wasi(start, files, uf));
    core = instance.exports as unknown as Exports;
    core._initialize();
    core.uf_start();
    self.postMessage({ started: true });
  } else if ("text" in data) {
    core.uf_message(...give(memory, core, encoder.encode(data.text)));
  } else {
    core.uf_read_body(data.read, ...give(memory, core, encoder.encode(data.path)));
  }
};
