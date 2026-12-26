import { createTransport, type CoreError, type Transport } from "@u-fetch/ui";
import { SIGNED_IN } from "./callback";
import { ask, confirm, waiting } from "./dialogs";

/** Question du cœur, posée à l'utilisateur de cette page. */
type Question =
  | { kind: "file"; extensions: string[] }
  | { kind: "folder"; refused: string | null }
  | { kind: "passphrase"; create: boolean; refused: boolean }
  | { kind: "git"; host: string; refused: boolean }
  | { kind: "signIn"; url: string };

/** Messages du cœur (`uf_app::page`), par l'agent ou par le module WASM. */
export type Message =
  | { id: number; value: unknown }
  | { id: number; error: CoreError }
  | { channel: number; message: unknown }
  | { ask: number; question: Question }
  | { save: string; name: string }
  | { open: string };

/** Ce qui change d'un cœur à l'autre. */
export interface Link {
  send(message: string): void;
  readBody: Transport["readBody"];
  /** Dépose un fichier choisi ; rend ce qui le désigne pour le cœur. */
  upload(file: File): Promise<string | null>;
  download(id: string): Promise<Blob>;
  pickFolder(refused: string | null): Promise<string | null>;
  missing?: Transport["missing"];
  freeSpace?: Transport["freeSpace"];
}

export interface Connection {
  transport: Transport;
  /** Résolue quand le cœur est perdu. */
  closed: Promise<void>;
}

interface Pending {
  resolve(value: unknown): void;
  reject(error: CoreError): void;
}

export const LOST: CoreError = { code: "agent-lost", args: {} };

/** La page face à un cœur : appels, flux et questions. */
export function connectPage(link: Link) {
  const calls = new Map<number, Pending>();
  const channels = new Map<number, (message: unknown) => void>();
  let next = 0;
  let over = false;
  const send = (message: unknown) => link.send(JSON.stringify(message));

  const pickFile = async (extensions: string[]) => {
    const file = await chooseFile(extensions);
    return file && link.upload(file);
  };
  const answer = async (id: number, question: Question) => {
    let value: string | [string, string] | null = null;
    try {
      if (question.kind === "file") value = await pickFile(question.extensions);
      else if (question.kind === "folder") value = await link.pickFolder(question.refused);
      else if (question.kind === "git") value = await askGit(question.host, question.refused);
      else if (question.kind === "signIn") value = await signIn(question.url);
      else value = await askPassphrase(question.create, question.refused);
    } finally {
      send({ answer: id, value });
    }
  };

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
    readBody: link.readBody,
    frame: "frame.html",
    missing: link.missing,
    freeSpace: link.freeSpace,
  });

  return {
    transport,
    receive(message: Message) {
      if ("channel" in message) channels.get(message.channel)?.(message.message);
      else if ("ask" in message) void answer(message.ask, message.question);
      else if ("save" in message)
        void link.download(message.save).then((file) => download(file, message.name));
      else if ("open" in message) openPage(message.open);
      else if ("id" in message) {
        const call = calls.get(message.id);
        calls.delete(message.id);
        if ("error" in message) call?.reject(message.error);
        else call?.resolve(message.value);
      }
    },
    /** Le cœur est perdu : aucun appel n'aura de réponse. */
    lose() {
      over = true;
      for (const call of calls.values()) call.reject(LOST);
      calls.clear();
    },
  };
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

/** Un navigateur ne donne pas à l'agent le chemin d'un dossier : l'utilisateur l'écrit. */
export function askFolder(refused: string | null): Promise<string | null> {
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

/** Phrase de passe du coffre ; un nouveau coffre la demande deux fois. */
async function askPassphrase(create: boolean, refused: boolean): Promise<string | null> {
  const question = {
    title: create ? "web-vault-create-title" : "web-vault-title",
    text: create ? "web-vault-create-text" : "web-vault-text",
    label: "web-vault-passphrase",
    action: create ? "web-vault-save" : "web-vault-open",
    secret: true,
    cancel: true,
  };
  if (!create) return ask({ ...question, error: refused ? "web-vault-refused" : undefined });
  let error: string | undefined;
  for (;;) {
    const first = await ask({ ...question, error });
    if (first === null) return null;
    const second = await ask({ ...question, label: "web-vault-again" });
    if (second === null) return null;
    if (first === second) return first;
    error = "web-vault-differ";
  }
}

/** Compte d'un dépôt git distant : nom et jeton. */
async function askGit(host: string, refused: boolean): Promise<[string, string] | null> {
  const question = {
    title: "web-git-title",
    text: "web-git-text",
    args: { host },
    action: "web-git-connect",
    error: refused ? "web-git-refused" : undefined,
    cancel: true,
  };
  const user = await ask({ ...question, label: "web-git-user" });
  if (user === null) return null;
  const token = await ask({ ...question, label: "web-git-token", error: undefined, secret: true });
  return token === null ? null : [user.trim(), token.trim()];
}

/** Ouvre la page de connexion d'un fournisseur OAuth et attend son retour. */
async function signIn(url: string): Promise<string | null> {
  const args = { host: new URL(url).host };
  if (!(await confirm("web-sign-in-title", "web-sign-in-text", "web-sign-in-open", args)))
    return null;
  const channel = new BroadcastChannel(SIGNED_IN);
  const returned = new Promise<string>((resolve) => {
    channel.onmessage = ({ data }: MessageEvent<string>) => resolve(data);
  });
  openPage(url);
  const answer = await waiting("web-sign-in-title", "web-sign-in-waiting", args, returned);
  channel.close();
  return answer;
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
