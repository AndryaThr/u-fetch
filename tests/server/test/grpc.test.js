import assert from "node:assert/strict";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import grpc from "@grpc/grpc-js";
import { loadSync } from "@grpc/proto-loader";
import { createTestServer } from "../src/server.js";

const definition = loadSync("orders.proto", {
  includeDirs: [fileURLToPath(new URL("../protos/", import.meta.url))],
  longs: Number,
});
const { OrderService } = grpc.loadPackageDefinition(definition).orders.v1;
let server;
let client;

before(async () => {
  server = createTestServer();
  const url = await server.listenGrpc(0);
  client = new OrderService(url.replace("grpc://", ""), grpc.credentials.createInsecure());
});
after(async () => {
  client.close();
  await server.close();
});

const unary = (name, request, ...rest) =>
  new Promise((resolve, reject) =>
    client[name](request, ...rest, (error, reply) => (error ? reject(error) : resolve(reply))),
  );

test("unary, avec statut et détails d'erreur", async () => {
  assert.equal((await unary("getOrder", { id: "a" })).id, "a");
  const error = await unary("getOrder", { id: "missing" }).catch((e) => e);
  assert.equal(error.code, grpc.status.NOT_FOUND);
  assert.equal(error.details, "commande inconnue : é");
  const [details] = error.metadata.get("grpc-status-details-bin");
  assert.match(details.toString("latin1"), /google\.rpc\.ErrorInfo.*ORDER_UNKNOWN/s);
});

test("streaming serveur, terminé par une erreur demandée", async () => {
  const seen = [];
  const call = client.watchOrders({ count: 3, failCode: 14 });
  call.on("data", (order) => seen.push(order.sequence));
  const [error] = await once(call, "error");
  assert.deepEqual(seen, [1, 2, 3]);
  assert.equal(error.code, grpc.status.UNAVAILABLE);
});

test("streaming client et bidirectionnel", async () => {
  const summary = await new Promise((resolve, reject) => {
    const call = client.recordLines((error, reply) => (error ? reject(error) : resolve(reply)));
    call.write({ quantity: 2 });
    call.write({ quantity: 3 });
    call.end();
  });
  assert.deepEqual({ ...summary }, { lines: 2, quantity: 5 });
  const chat = client.chat();
  chat.write({ text: "bonjour" });
  assert.equal((await once(chat, "data"))[0].text, "bonjour");
  chat.end();
  await once(chat, "end");
});

test("métadonnées et trailers", async () => {
  const metadata = new grpc.Metadata();
  metadata.set("x-tenant", "acme");
  const call = client.inspect({}, metadata, () => {});
  const [headers] = await once(call, "metadata");
  assert.deepEqual(headers.get("x-served-by"), ["u-fetch"]);
  const [status] = await once(call, "status");
  assert.deepEqual(status.metadata.get("x-cost"), ["3"]);
});

test("port TLS avec le certificat de test", async () => {
  const url = await server.listenGrpcs(0);
  const ca = readFileSync(new URL("../certs/ca.crt", import.meta.url));
  // Par son nom : Node refuse une adresse IP comme nom de serveur TLS.
  const secure = new OrderService(`localhost:${new URL(url).port}`, grpc.credentials.createSsl(ca));
  const reply = await new Promise((resolve, reject) =>
    secure.getOrder({ id: "s" }, (error, order) => (error ? reject(error) : resolve(order))),
  );
  assert.equal(reply.id, "s");
  secure.close();
});
