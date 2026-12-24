// WebSocket (plan 42). Les routes sont hors du routeur HTTP : elles répondent à
// l'upgrade, qui n'a pas d'objet `res`.
import { WebSocketServer } from "ws";
import { sleep } from "../http.js";
import { graphqlSocket } from "./graphql.js";
import { stompSocket } from "./stomp.js";

const DESCRIPTIONS = {
  "/ws/echo": "Renvoie chaque message ; ?room=, sous-protocoles chat.v2 et chat.v1",
  "/ws/ticker": "Un message toutes les ?interval= ms (100), ?count= messages puis 1000",
  "/ws/auth": "401 avec body JSON sans `Authorization: Bearer token`",
  "/ws/jsonrpc": "JSON-RPC 2.0 : echo, add, slow ; `mute` ne répond jamais",
  "/ws/close": "Ferme aussitôt avec ?code= et ?reason=",
  "/ws/flaky":
    "Coupe la connexion sans trame de fermeture après ?after= messages reçus (1) ; ?clean=1 : ferme avec le code 1000",
  "/ws/binary": "Envoie les 256 octets possibles, puis renvoie les trames binaires",
  "/ws/large": "Envoie ?size= caractères (1 Mio) en ?fragments= fragments (8)",
  "/graphql":
    "Subscriptions GraphQL (graphql-transport-ws, graphql-ws) ; ?token= exigé, ?silent=1, ?legacy=1",
  "/ws/stomp":
    "Broker STOMP 1.0 à 1.2 (?version=) : /topic/*, /queue/* avec accusés, /app/echo ; guest/guest",
  "/ws/flood": "Envoie ?count= messages (100000), à ?rate= par seconde (0 : au plus vite)",
};

const HANDLERS = {
  "/graphql": graphqlSocket,
  "/ws/stomp": stompSocket,
  "/ws/echo": (socket, { url, req }) => {
    socket.on("message", (data, binary) => {
      const text = data.toString();
      if (!binary && text === "headers") return socket.send(JSON.stringify(req.headers));
      if (!binary && text === "query") {
        return socket.send(JSON.stringify(Object.fromEntries(url.searchParams)));
      }
      socket.send(data, { binary });
    });
  },
  "/ws/ticker": async (socket, { number }) => {
    const count = number("count", Infinity);
    for (let tick = 1; tick <= count && socket.readyState === socket.OPEN; tick++) {
      socket.send(JSON.stringify({ type: "tick", tick }));
      await sleep(number("interval", 100));
    }
    socket.close(1000, "fini");
  },
  "/ws/auth": (socket) => socket.send(JSON.stringify({ type: "welcome", session: "s-1" })),
  "/ws/jsonrpc": (socket) => {
    socket.on("message", async (data) => {
      const reply = (body) => socket.send(JSON.stringify({ jsonrpc: "2.0", ...body }));
      let call;
      try {
        call = JSON.parse(data.toString());
      } catch {
        return reply({ id: null, error: { code: -32700, message: "Parse error" } });
      }
      const { id, method, params } = call;
      if (id === undefined || method === "mute") return;
      if (method === "echo") return reply({ id, result: params ?? null });
      if (method === "add") return reply({ id, result: params.reduce((a, b) => a + b, 0) });
      if (method === "slow") {
        await sleep(params?.ms ?? 200);
        return reply({ id, result: "fini" });
      }
      reply({ id, error: { code: -32601, message: "Method not found" } });
    });
  },
  "/ws/close": (socket, { number, url }) =>
    socket.close(number("code", 1000), url.searchParams.get("reason") ?? ""),
  "/ws/flaky": (socket, { number, url }) => {
    let left = number("after", 1);
    socket.on("message", (data, binary) => {
      socket.send(data, { binary }, () => {
        if (--left !== 0) return;
        if (url.searchParams.has("clean")) socket.close(1000);
        else socket.terminate();
      });
    });
  },
  "/ws/binary": (socket) => {
    socket.send(Buffer.from(Array.from({ length: 256 }, (_, i) => i)));
    socket.on("message", (data, binary) => socket.send(data, { binary }));
  },
  "/ws/large": (socket, { number }) => {
    const size = number("size", 1024 * 1024);
    const text = "0123456789é".repeat(Math.ceil(size / 11)).slice(0, size);
    const fragments = number("fragments", 8);
    const step = Math.ceil(size / fragments);
    for (let i = 0; i < fragments; i++) {
      socket.send(text.slice(i * step, (i + 1) * step), { fin: i === fragments - 1 });
    }
  },
  "/ws/flood": async (socket, { number }) => {
    const [count, rate] = [number("count", 100_000), number("rate", 0)];
    const started = performance.now();
    for (let sent = 0; sent < count && socket.readyState === socket.OPEN;) {
      const due = rate ? Math.floor(((performance.now() - started) / 1000) * rate) : sent + 1000;
      for (; sent < Math.min(due, count); sent++) socket.send(`{"seq":${sent}}`);
      // Sans limite de débit, attend que le client suive.
      while (socket.bufferedAmount > 4 * 1024 * 1024) await sleep(1);
      await sleep(rate ? 1 : 0);
    }
    socket.close(1000, "fini");
  },
};

export function wsRoutes() {
  const server = new WebSocketServer({
    noServer: true,
    maxPayload: 64 * 1024 * 1024,
    perMessageDeflate: { threshold: 0 },
    handleProtocols: (asked, req) => {
      const known = ["chat.v2", "chat.v1", "mqtt", "graphql-transport-ws", "graphql-ws"];
      known.push("v12.stomp", "v11.stomp", "v10.stomp");
      if (/[?&]legacy=1/.test(req.url)) known.reverse();
      return known.find((name) => asked.has(name)) ?? false;
    },
  });
  return {
    describe: () =>
      Object.entries(DESCRIPTIONS).map(([path, description]) => ({
        method: "WS",
        path,
        description,
      })),
    /** Traite l'upgrade ; `false` si la route n'est pas à nous. */
    upgrade(req, socket, head, url) {
      const handler = HANDLERS[url.pathname];
      if (!handler) return false;
      if (url.pathname === "/ws/auth" && req.headers.authorization !== "Bearer token") {
        refuse(socket, 401, "Unauthorized", { error: "unauthorized", message: "token manquant" });
        return true;
      }
      const number = (name, fallback) => {
        const value = url.searchParams.get(name);
        return value === null ? fallback : Number(value);
      };
      server.handleUpgrade(req, socket, head, (client) => {
        client.on("error", () => {});
        handler(client, { req, url, number });
      });
      return true;
    },
    close() {
      for (const client of server.clients) client.terminate();
      server.close();
    },
  };
}

/** Réponse HTTP à un upgrade refusé. */
export function refuse(socket, status, reason, body) {
  const json = JSON.stringify(body);
  socket.end(
    `HTTP/1.1 ${status} ${reason}\r\nContent-Type: application/json\r\n` +
      `Content-Length: ${Buffer.byteLength(json)}\r\nConnection: close\r\n\r\n${json}`,
  );
}
