// Socket.IO (plan 44). Le protocole v2 (Engine.IO 3) passe par `allowEIO3` du
// serveur v4 ; les v3 et v4 partagent le même protocole réseau. Les paquets
// `socket.io@2` et `@3` ne sont plus corrigés, d'où leur absence.
import { Server } from "socket.io";
import parser from "socket.io-msgpack-parser";

const VARIANTS = {
  "/sio2": { allowEIO3: true },
  "/sio3": {},
  "/sio4": {},
  // Refuse le WebSocket : le client doit se replier sur le long-polling.
  "/sio-polling": { transports: ["polling"], allowEIO3: true },
  "/sio-msgpack": { parser, allowEIO3: true },
};

const wire = (space) => {
  space.on("connection", (socket) => {
    socket.emit("welcome", { namespace: space.name, auth: socket.handshake.auth ?? null });
    socket.on("echo", (...args) => {
      const ack = typeof args.at(-1) === "function" ? args.pop() : null;
      if (ack) ack(...args);
      else socket.emit("echo", ...args);
    });
    socket.on("join", (room, name, ack) => {
      socket.emit("state", { room, players: [name] });
      ack?.({ ok: true });
    });
    socket.on("binary", (data) => socket.emit("binary", { size: data.length }, data));
    socket.on("silent", () => {});
    socket.on("kick", () => socket.disconnect(true));
  });
};

export function socketioRoutes(httpServer) {
  const servers = Object.entries(VARIANTS).map(([path, options]) => {
    const io = new Server(httpServer, {
      path,
      serveClient: false,
      destroyUpgrade: false,
      pingInterval: 300,
      pingTimeout: 2000,
      ...options,
    });
    wire(io.of("/"));
    wire(io.of("/game"));
    io.of("/private").use((socket, next) =>
      next(socket.handshake.auth?.token === "secret" ? undefined : new Error("token refusé")),
    );
    wire(io.of("/private"));
    return io;
  });
  return {
    describe: () =>
      Object.keys(VARIANTS).map((path) => ({
        method: "SIO",
        path,
        description:
          "Socket.IO : namespaces /, /game, /private (auth.token) ; echo, join, binary, silent, kick",
      })),
    owns: (pathname) => Object.keys(VARIANTS).some((path) => pathname.startsWith(`${path}/`)),
    close() {
      for (const io of servers) io.engine.close();
    },
  };
}
