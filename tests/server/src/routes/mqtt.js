// Broker MQTT 3.1.1 et 5 (plan 48) : TCP, TLS ou WebSocket, un port par transport.
import { readFileSync } from "node:fs";
import http from "node:http";
import net from "node:net";
import tls from "node:tls";
import { Aedes } from "aedes";
import { createWebSocketStream, WebSocketServer } from "ws";

const SCHEMES = { tcp: "mqtt", tls: "mqtts", ws: "ws" };

/**
 * Broker partagé par ses ports. Nom et mot de passe : `mqtt` / `mqtt`, ou aucun des deux.
 * Le topic `server/kick` déconnecte son auteur, sans prévenir en 3.1.1.
 */
export async function mqttBroker() {
  const broker = await Aedes.createBroker();
  broker.authenticate = (_client, username, password, done) => {
    const accepted = !username || (username === "mqtt" && String(password) === "mqtt");
    if (accepted) return done(null, true);
    done(Object.assign(new Error("refusé"), { returnCode: 4 }), false);
  };
  broker.on("publish", (packet, client) => {
    if (client && packet.topic === "server/kick") client.conn.destroy();
  });
  const servers = [];
  return {
    listen(transport, port, host) {
      let server;
      if (transport === "ws") {
        server = http.createServer((_req, res) => res.writeHead(426).end());
        const sockets = new WebSocketServer({ server, handleProtocols: () => "mqtt" });
        sockets.on("connection", (socket, req) => {
          const stream = createWebSocketStream(socket);
          stream.on("error", () => {});
          broker.handle(stream, req);
        });
      } else if (transport === "tls") {
        const certs = new URL("../../certs/", import.meta.url);
        server = tls.createServer(
          {
            key: readFileSync(new URL("server.key", certs)),
            cert: readFileSync(new URL("server.crt", certs)),
          },
          broker.handle,
        );
      } else {
        server = net.createServer(broker.handle);
      }
      servers.push(server);
      return new Promise((resolve, reject) => {
        server.once("error", reject);
        server.listen(port, host, () =>
          resolve(`${SCHEMES[transport]}://${host}:${server.address().port}`),
        );
      });
    },
    async close() {
      await new Promise((resolve) => broker.close(resolve));
      for (const server of servers) {
        server.closeAllConnections?.();
        server.close();
      }
    },
  };
}
