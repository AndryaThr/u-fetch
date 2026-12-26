import CoreWorker from "./core/core.worker?worker";
import type { CoreMessage } from "./core/core.worker";
import FilesWorker from "./core/files.worker?worker";
import type { FilesMessage, Mount } from "./core/files.worker";
import type { BodyRead, Joined, Relay, ToPage } from "./core/shared";
import { browserName } from "@u-fetch/ui/browser";
import wasmUrl from "./core/uf_core_wasm.wasm?url";
import { pickFolder, savedMounts } from "./folders";
import { connectPage, type Connection, type Message } from "./page";

/** Bornes de la mémoire partagée, en pages de 64 Kio (celles de l'édition de liens). */
const INITIAL_PAGES = 512;
const MAX_PAGES = 16_384;

/** Un seul cœur par navigateur : deux onglets abîmeraient les mêmes fichiers. */
const LOCK = "u-fetch-core";
/** `startCore` échoue avec cette valeur quand un autre onglet a le cœur. */
export const TAKEN = Symbol("core already open");

/** Délai laissé à la page précédente pour rendre le cœur, quand on recharge. */
const HANDOVER = 3_000;

/** Réserve le cœur à cet onglet, jusqu'à sa fermeture. */
const reserve = () =>
  new Promise<boolean>((resolve) => {
    navigator.locks
      .request(LOCK, { signal: AbortSignal.timeout(HANDOVER) }, () => {
        resolve(true);
        return new Promise<never>(() => {});
      })
      .catch(() => resolve(false));
  });

/** Attend que l'autre onglet rende le cœur, sans le prendre. */
export const coreFree = () => navigator.locks.request(LOCK, { mode: "shared" }, () => {});

/** Démarre le cœur dans cette page ; `blocked` : un serveur n'autorise pas cette page. */
export async function startCore(relay: Relay | null, blocked: () => void): Promise<Connection> {
  if (!(await reserve())) throw TAKEN;
  const [module, mounts] = await Promise.all([
    WebAssembly.compileStreaming(fetch(wasmUrl)),
    savedMounts(),
  ]);
  const joined: Joined = {
    module,
    memory: new WebAssembly.Memory({ initial: INITIAL_PAGES, maximum: MAX_PAGES, shared: true }),
    env: [
      `LANG=${navigator.language.replace("-", "_")}`,
      "HOME=/collections",
      // Dossier de la page, sans barre finale : elle peut vivre sous `/app/`.
      `UF_ORIGIN=${new URL(".", location.href).href.slice(0, -1)}`,
      `UF_SYSTEM=${browserName()}`,
      // Une équipe qui héberge cette page y écrit `off`, ou l'adresse de son serveur.
      `UF_FEEDBACK=${document.querySelector<HTMLMetaElement>('meta[name="u-fetch-feedback"]')?.content ?? ""}`,
    ],
    relay,
    tids: new Int32Array(new SharedArrayBuffer(8)).fill(1),
  };
  const files = new FilesWorker();
  const core = new CoreWorker();
  const toFiles = (message: FilesMessage, transfer: Transferable[] = []) =>
    files.postMessage(message, transfer);
  const toCore = (message: CoreMessage, transfer: Transferable[] = []) =>
    core.postMessage(message, transfer);
  const askFiles = <T>(message: { put: string; file: Blob } | { get: string } | { mount: Mount }) =>
    new Promise<T>((resolve, reject) => {
      const { port1, port2 } = new MessageChannel();
      port1.onmessage = ({ data }: MessageEvent<{ value: T } | { error: string }>) =>
        "value" in data ? resolve(data.value) : reject(new Error(data.error));
      toFiles({ ...message, reply: port2 }, [port2]);
    });

  const reads = new Map<number, (read: BodyRead) => void>();
  let lastRead = 0;
  let uploads = 0;
  const { transport, receive, lose } = connectPage({
    // Avec ou sans relais ; l'agent, lui, offre toute l'application.
    essential: true,
    // Les réponses vont dans le stockage du site, dont la place est comptée.
    freeSpace: async () => {
      const { quota, usage } = await navigator.storage.estimate();
      return quota === undefined ? undefined : Math.max(0, quota - (usage ?? 0));
    },
    send: (text) => toCore({ text }),
    readBody: (path, signal) =>
      new Promise((resolve, reject) => {
        const id = ++lastRead;
        const type = path.startsWith("/lines/") ? "application/json" : "application/octet-stream";
        reads.set(id, ({ found, size, data }) =>
          resolve(
            new Response(found ? data : null, {
              status: found ? 200 : 404,
              headers: { "Content-Type": type, "X-Body-Size": String(size) },
            }),
          ),
        );
        signal?.addEventListener("abort", () => {
          reads.delete(id);
          reject(signal.reason as Error);
        });
        toCore({ read: id, path });
      }),
    upload: (file) =>
      askFiles<string>({
        put: `/tmp/open/${++uploads}/${file.name.replaceAll(/[/\\:*?"<>|]/g, "_")}`,
        file,
      }),
    download: (path) => askFiles<Blob>({ get: path }),
    pickFolder: (refused) => pickFolder(refused, (mount) => askFiles<null>({ mount })),
  });

  // Les threads parlent chacun de leur côté : `seq` rend l'ordre.
  const early = new Map<number, string>();
  let expected = 1;
  const listen = ({ data }: MessageEvent<ToPage | BodyRead | { blocked: true }>) => {
    if ("body" in data) {
      reads.get(data.body)?.(data);
      reads.delete(data.body);
    } else if ("blocked" in data) {
      blocked();
    } else if ("seq" in data) {
      early.set(data.seq, data.text);
      for (let text; (text = early.get(expected)) !== undefined; expected++) {
        early.delete(expected);
        receive(JSON.parse(text) as Message);
      }
    }
  };
  const started = (worker: Worker) =>
    new Promise<void>((resolve, reject) => {
      worker.onerror = (event) => reject(new Error(event.message));
      worker.onmessage = (event: MessageEvent<object>) => {
        if ("started" in event.data) resolve();
        else listen(event as MessageEvent<ToPage | BodyRead | { blocked: true }>);
      };
    });
  const link = new MessageChannel();
  const ready = Promise.all([started(files), started(core)]);
  toFiles({ start: joined, core: link.port1, mounts }, [link.port1]);
  toCore({ start: joined, files: link.port2 }, [link.port2]);
  await ready;
  const closed = new Promise<void>((resolve) => {
    const lost = () => {
      lose();
      resolve();
    };
    files.onerror = lost;
    core.onerror = lost;
  });
  return { transport, closed };
}
