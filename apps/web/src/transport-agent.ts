import { createTransport, type CoreError, type Transport } from "@u-fetch/ui";
import { ask } from "./dialogs";

/** Code de fermeture de l'agent quand il refuse le jeton. */
const REFUSED_CODE = 4401;
/** `connect` échoue avec cette valeur quand le jeton est refusé. */
export const REFUSED = Symbol("token refused");

/** Question de l'agent, posée à l'utilisateur de cette page. */
type Question = { kind: "file"; extensions: string[] } | { kind: "folder"; refused: string | null };

type Message =
  | { ready: string }
  | { id: number; value: unknown }
  | { id: number; error: CoreError }
  | { channel: number; message: unknown }
  | { ask: number; question: Question }
  | { save: string; name: string }
  | { open: string };

export interface Agent {
  transport: Transport;
  /** Résolue quand la connexion est perdue. */
  closed: Promise<void>;
}

interface Pending {
  resolve(value: unknown): void;
  reject(error: CoreError): void;
}

const LOST: CoreError = { code: "agent-lost", args: {} };

/** Transport vers un agent `ufetch serve` à l'adresse `origin`. */
export async function connect(origin: string, token: string): Promise<Agent> {
  const socket = new WebSocket(`${origin.replace(/^http/, "ws")}/api/socket`);
  const calls = new Map<number, Pending>();
  const channels = new Map<number, (message: unknown) => void>();
  let next = 0;
  let over = false;

  const send = (message: unknown) => socket.send(JSON.stringify(message));
  const http = (path: string, init: RequestInit = {}) =>
    fetch(`${origin}/api${path}`, { ...init, headers: { Authorization: `Bearer ${token}` } });

  const pickFile = async (extensions: string[]): Promise<string | null> => {
    const file = await chooseFile(extensions);
    if (!file) return null;
    const sent = await http(`/files?name=${encodeURIComponent(file.name)}`, {
      method: "POST",
      body: file,
    });
    return sent.ok ? sent.text() : null;
  };
  const answer = async (id: number, question: Question) => {
    let value: string | null = null;
    try {
      value =
        question.kind === "file"
          ? await pickFile(question.extensions)
          : await askFolder(question.refused);
    } finally {
      send({ answer: id, value });
    }
  };

  const receive = (message: Message) => {
    if ("channel" in message) channels.get(message.channel)?.(message.message);
    else if ("ask" in message) void answer(message.ask, message.question);
    else if ("save" in message) {
      void http(`/files/${message.save}`)
        .then((file) => file.blob())
        .then((file) => download(file, message.name));
    } else if ("open" in message) openPage(message.open);
    else if ("id" in message) {
      const call = calls.get(message.id);
      calls.delete(message.id);
      if ("error" in message) call?.reject(message.error);
      else call?.resolve(message.value);
    }
  };

  const closed = new Promise<void>((resolve) => {
    socket.addEventListener("close", () => {
      over = true;
      for (const call of calls.values()) call.reject(LOST);
      calls.clear();
      resolve();
    });
  });
  await new Promise<void>((resolve, reject) => {
    socket.onopen = () => send({ token });
    socket.onclose = (event) => reject(event.code === REFUSED_CODE ? REFUSED : LOST);
    socket.onmessage = (event) => {
      const message = JSON.parse(event.data as string) as Message;
      if ("ready" in message) resolve();
      else receive(message);
    };
  });

  const transport = createTransport({
    invoke: (command, args) =>
      new Promise((resolve, reject) => {
        // oxlint-disable-next-line typescript/prefer-promise-reject-errors -- les commandes échouent avec une `CoreError`, comme par l'IPC Tauri
        if (over) return reject(LOST);
        const id = ++next;
        calls.set(id, { resolve, reject });
        const values = Object.entries(args).map(([name, value]) => {
          if (typeof value !== "function") return [name, value];
          const channel = ++next;
          channels.set(channel, value as (message: unknown) => void);
          return [name, { $channel: channel }];
        });
        send({ id, command, args: Object.fromEntries(values) });
      }),
    readBody: (path, signal) => http(path, { signal }),
  });
  return { transport, closed };
}

function chooseFile(extensions: string[]): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = extensions.map((extension) => `.${extension}`).join(",");
    input.onchange = () => resolve(input.files?.[0] ?? null);
    input.oncancel = () => resolve(null);
    input.click();
  });
}

/** Un navigateur ne donne pas le chemin d'un dossier : l'utilisateur l'écrit. */
function askFolder(refused: string | null): Promise<string | null> {
  return ask({
    title: "web-folder-title",
    text: "web-folder-text",
    label: "web-folder-path",
    action: "web-folder-choose",
    error: refused === null ? undefined : "web-folder-refused",
    value: refused ?? "",
    cancel: true,
  });
}

function download(file: Blob, name: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(file);
  link.download = name;
  link.click();
  // Le navigateur a pris le contenu : l'adresse peut disparaître ensuite.
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

/** Lien externe sans accès à cette page, ou nouvelle fenêtre de l'application. */
function openPage(url: string) {
  if (/^https?:/.test(url)) window.open(url, "_blank", "noopener");
  else window.open(url, "_blank");
}
