import { askFolder, connectPage, LOST, type Connection, type Message } from "./page";

/** Code de fermeture de l'agent quand il refuse le jeton. */
const REFUSED_CODE = 4401;
/** `connect` échoue avec cette valeur quand le jeton est refusé. */
export const REFUSED = Symbol("token refused");

/** Transport vers un agent `ufetch serve` à l'adresse `origin`. */
export async function connect(origin: string, token: string): Promise<Connection> {
  const socket = new WebSocket(`${origin.replace(/^http/, "ws")}/api/socket`);
  const http = (path: string, init: RequestInit = {}) =>
    fetch(`${origin}/api${path}`, { ...init, headers: { Authorization: `Bearer ${token}` } });
  const { transport, receive, lose } = connectPage({
    send: (message) => socket.send(message),
    readBody: (path, signal) => http(path, { signal }),
    async upload(file) {
      const sent = await http(`/files?name=${encodeURIComponent(file.name)}`, {
        method: "POST",
        body: file,
      });
      return sent.ok ? sent.text() : null;
    },
    download: async (id) => (await http(`/files/${id}`)).blob(),
    pickFolder: askFolder,
  });
  const closed = new Promise<void>((resolve) => {
    socket.addEventListener("close", () => {
      lose();
      resolve();
    });
  });
  await new Promise<void>((resolve, reject) => {
    socket.onopen = () => socket.send(JSON.stringify({ token }));
    socket.onclose = (event) => reject(event.code === REFUSED_CODE ? REFUSED : LOST);
    socket.onmessage = (event) => {
      const message = JSON.parse(event.data as string) as Message | { ready: string };
      if ("ready" in message) resolve();
      else receive(message);
    };
  });
  return { transport, closed };
}
