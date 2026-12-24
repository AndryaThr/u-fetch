// Broker STOMP sur WebSocket (plan 42, lot P4). `/topic/*` diffuse à tous,
// `/queue/*` livre à un seul abonné et attend son accusé s'il en a demandé.
import { isUtf8 } from "node:buffer";
import { randomUUID } from "node:crypto";

const VERSIONS = ["1.2", "1.1", "1.0"];
const CODES = { "\\n": "\n", "\\r": "\r", "\\c": ":", "\\\\": "\\" };

/** Abonnements de toutes les connexions. */
const subscribers = new Set();
/** Messages d'une file sans abonné. */
const queues = new Map();

function parse(buffer) {
  const end = buffer.indexOf("\n\n");
  if (end < 0) throw new Error("trame sans fin de headers");
  const [command, ...lines] = buffer.subarray(0, end).toString().split("\n");
  const raw = command === "CONNECT" || command === "STOMP";
  const read = (text) => (raw ? text : text.replace(/\\[nrc\\]/g, (code) => CODES[code]));
  const headers = {};
  for (const line of lines) {
    const at = line.indexOf(":");
    headers[read(line.slice(0, at))] ??= read(line.slice(at + 1));
  }
  const rest = buffer.subarray(end + 2);
  const length = headers["content-length"] ? Number(headers["content-length"]) : rest.indexOf(0);
  if (length < 0 || rest[length] !== 0) throw new Error("trame sans octet nul");
  return { command, headers, body: rest.subarray(0, length) };
}

/** `raw` : STOMP 1.0 n'a pas d'échappement. */
function render(command, headers, body = "", raw = command === "CONNECTED") {
  const write = (text) =>
    raw
      ? text
      : text
          .replaceAll("\\", "\\\\")
          .replaceAll("\n", "\\n")
          .replaceAll("\r", "\\r")
          .replaceAll(":", "\\c");
  const lines = Object.entries(headers).map(([k, v]) => `${write(k)}:${write(String(v))}\n`);
  return Buffer.concat([
    Buffer.from(`${command}\n${lines.join("")}\n`),
    Buffer.from(body),
    Buffer.from([0]),
  ]);
}

function deliver(subscriber, message) {
  const { socket, id, ack, pending, raw } = subscriber;
  const headers = {
    ...message.headers,
    subscription: id,
    "message-id": message.id,
    destination: message.destination,
    "content-length": message.body.length,
  };
  if (ack !== "auto") {
    headers.ack = randomUUID();
    pending.set(headers.ack, message);
  }
  // Un message texte de WebSocket doit être de l'UTF-8.
  const binary = !isUtf8(message.body);
  socket.send(render("MESSAGE", headers, message.body, raw), { binary });
}

function route(message) {
  const wanted = [...subscribers].filter((s) => s.destination === message.destination);
  if (message.destination.startsWith("/topic/")) {
    for (const subscriber of wanted) deliver(subscriber, message);
  } else if (wanted[0]) deliver(wanted[0], message);
  else {
    const waiting = queues.get(message.destination) ?? [];
    queues.set(message.destination, [...waiting, message]);
  }
}

export function stompSocket(socket, { url }) {
  const offered = url.searchParams.get("version");
  const mine = new Set();
  let connected = false;
  let raw = false;
  let beat;
  const fail = (message, body) => {
    socket.send(render("ERROR", { message }, body), { binary: false });
    socket.close(1002);
  };
  const settle = (headers, accept) => {
    const key = headers.id ?? headers.ack;
    const owner = [...mine].find(
      (s) =>
        s.pending.has(key) ||
        (s.id === headers.subscription &&
          [...s.pending.values()].some((m) => m.id === headers["message-id"])),
    );
    if (!owner) return fail("accusé inconnu", JSON.stringify(headers));
    const own = owner.pending.has(key)
      ? key
      : [...owner.pending].find(([, m]) => m.id === headers["message-id"])[0];
    const message = owner.pending.get(own);
    // `client` : accuse aussi tout ce qui précède.
    for (const known of owner.pending.keys()) {
      if (known === own || owner.ack === "client") owner.pending.delete(known);
      if (known === own) break;
    }
    route({
      id: randomUUID(),
      destination: accept ? "/topic/acked" : "/topic/nacked",
      headers: { "original-id": message.id },
      body: message.body,
    });
  };
  const handle = ({ command, headers, body }) => {
    if (!connected) {
      if (command !== "CONNECT" && command !== "STOMP") return fail("CONNECT attendu", command);
      if (headers.login !== undefined && headers.passcode !== "guest") {
        return fail("Bad CONNECT", "Access refused for user");
      }
      const asked = (headers["accept-version"] ?? "1.0").split(",");
      const version = offered ?? VERSIONS.find((known) => asked.includes(known));
      const [sends, wants] = (headers["heart-beat"] ?? "0,0").split(",").map(Number);
      if (wants) beat = setInterval(() => socket.send("\n"), Math.max(wants, 50));
      connected = true;
      raw = version === "1.0";
      const own = { server: "u-fetch-test/1", "heart-beat": `50,${sends ? 50 : 0}` };
      // STOMP 1.0 n'annonce pas sa version.
      if (version !== "1.0") own.version = version;
      return socket.send(render("CONNECTED", { ...own, host: headers.host ?? "" }), {
        binary: false,
      });
    }
    if (command === "SEND") {
      const { destination, "content-length": _, receipt, ...kept } = headers;
      if (!destination) return fail("destination manquante", "");
      const target = destination === "/app/echo" ? "/topic/echo" : destination;
      if (receipt) kept["original-receipt"] = receipt;
      route({ id: randomUUID(), destination: target, headers: kept, body });
    } else if (command === "SUBSCRIBE") {
      const { destination, id = destination, ack = "auto" } = headers;
      const subscriber = { socket, id, destination, ack, pending: new Map(), raw };
      mine.add(subscriber);
      subscribers.add(subscriber);
      const waiting = queues.get(destination) ?? [];
      queues.delete(destination);
      for (const message of waiting) deliver(subscriber, message);
    } else if (command === "UNSUBSCRIBE") {
      for (const known of mine) {
        if (known.id !== headers.id) continue;
        mine.delete(known);
        subscribers.delete(known);
      }
    } else if (command === "ACK" || command === "NACK") settle(headers, command === "ACK");
    else if (command !== "DISCONNECT") return fail("commande inconnue", command);
    if (headers.receipt) {
      socket.send(render("RECEIPT", { "receipt-id": headers.receipt }), { binary: false });
    }
  };
  socket.on("message", (data) => {
    if (/^[\r\n]*$/.test(data.toString("latin1"))) return;
    try {
      handle(parse(data));
    } catch (error) {
      fail(error.message, "");
    }
  });
  socket.on("close", () => {
    clearInterval(beat);
    for (const known of mine) {
      subscribers.delete(known);
      // Pas accusés : rendus à la file.
      for (const message of known.pending.values()) route(message);
    }
  });
}
