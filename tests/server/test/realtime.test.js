import assert from "node:assert/strict";
import { once } from "node:events";
import http from "node:http";
import { test } from "node:test";
import { Client } from "@stomp/stompjs";
import { WebSocket } from "ws";
import { useServer } from "./helpers.js";

const ctx = useServer();
const connect = (path, ...args) => new WebSocket(ctx.url.replace("http", "ws") + path, ...args);

async function collect(socket) {
  const messages = [];
  socket.on("message", (data, binary) => messages.push(binary ? data : data.toString()));
  const [code, reason] = await once(socket, "close");
  return { messages, code, reason: reason.toString() };
}

test("echo garde le texte, le binaire et le sous-protocole", async () => {
  const socket = connect("/ws/echo?room=a", ["chat.v1", "chat.v2"]);
  await once(socket, "open");
  assert.equal(socket.protocol, "chat.v2");
  socket.send("bonjour");
  assert.equal((await once(socket, "message"))[0].toString(), "bonjour");
  socket.send(Buffer.from([1, 2]));
  assert.deepEqual((await once(socket, "message"))[0], Buffer.from([1, 2]));
  socket.send("query");
  assert.equal((await once(socket, "message"))[0].toString(), '{"room":"a"}');
  socket.close();
});

test("un upgrade refusé porte un statut et un body", async () => {
  const socket = connect("/ws/auth");
  const [, res] = await once(socket, "unexpected-response");
  assert.equal(res.statusCode, 401);
  assert.equal(JSON.parse((await res.toArray()).join("")).error, "unauthorized");
  const allowed = connect("/ws/auth", { headers: { authorization: "Bearer token" } });
  assert.match((await once(allowed, "message"))[0].toString(), /welcome/);
  allowed.close();
});

test("ticker, close, flood et large", async () => {
  const ticker = await collect(connect("/ws/ticker?interval=1&count=3"));
  assert.deepEqual([ticker.messages.length, ticker.code, ticker.reason], [3, 1000, "fini"]);
  const closed = await collect(connect("/ws/close?code=4001&reason=non"));
  assert.deepEqual([closed.code, closed.reason], [4001, "non"]);
  const flood = await collect(connect("/ws/flood?count=5000"));
  assert.equal(flood.messages.length, 5000);
  assert.equal(flood.messages.at(-1), '{"seq":4999}');
  const large = connect("/ws/large?size=5000&fragments=3");
  assert.equal((await once(large, "message"))[0].toString().length, 5000);
  large.close();
});

test("flaky coupe sans trame de fermeture, jsonrpc répond", async () => {
  const flaky = connect("/ws/flaky?after=2");
  await once(flaky, "open");
  const done = collect(flaky);
  flaky.send("a");
  flaky.send("b");
  const { messages, code } = await done;
  assert.deepEqual([messages, code], [["a", "b"], 1006]);
  const clean = connect("/ws/flaky?after=1&clean=1");
  await once(clean, "open");
  const closed = collect(clean);
  clean.send("a");
  assert.equal((await closed).code, 1000);
  const rpc = connect("/ws/jsonrpc");
  await once(rpc, "open");
  rpc.send('{"jsonrpc":"2.0","id":7,"method":"add","params":[2,3]}');
  assert.deepEqual(JSON.parse((await once(rpc, "message"))[0]), {
    jsonrpc: "2.0",
    id: 7,
    result: 5,
  });
  rpc.close();
});

test("sse : reprise, POST, types et fragments", async () => {
  const all = await (await ctx.fetch("/sse?count=3")).text();
  assert.match(all, /retry: 50/);
  assert.equal(all.match(/^id:/gm).length, 3);
  const resumed = await ctx.fetch("/sse?count=3", { headers: { "last-event-id": "2" } });
  assert.deepEqual((await resumed.text()).match(/^id: \d/gm), ["id: 3"]);
  await assert.rejects(async () => (await ctx.fetch("/sse?count=5&dropAfter=2")).text());
  const post = await ctx.fetch("/sse/post?count=1", { method: "POST", body: "salut" });
  assert.match(await post.text(), /"body":"salut"/);
  assert.match(await (await ctx.fetch("/sse/typed")).text(), /event: order\.paid/);
  assert.match(await (await ctx.fetch("/sse/llm")).text(), /data: \[DONE\]/);
});

test("socket.io : v4 en polling et v2 en WebSocket", async () => {
  const open = await (await ctx.fetch("/sio4/?EIO=4&transport=polling")).text();
  assert.match(open, /^0\{"sid"/);
  const v2 = connect("/sio2/?EIO=3&transport=websocket");
  assert.match((await once(v2, "message"))[0].toString(), /^0\{"sid"/);
  v2.close();
  assert.equal((await ctx.fetch("/sio-polling/?EIO=4&transport=websocket")).status, 400);
});

test("STOMP : le client officiel s'abonne, envoie, accuse et est refusé", async () => {
  const open = (options) =>
    new Promise((resolve, reject) => {
      const client = new Client({
        webSocketFactory: () => connect("/ws/stomp", ["v12.stomp"]),
        reconnectDelay: 0,
        onConnect: () => resolve(client),
        onStompError: (frame) => reject(new Error(frame.headers.message)),
        ...options,
      });
      client.activate();
    });
  const client = await open({ connectHeaders: { login: "guest", passcode: "guest" } });
  const next = (destination, headers) =>
    new Promise((resolve) => client.subscribe(destination, resolve, headers));
  const echo = next("/topic/echo");
  client.publish({ destination: "/app/echo", body: "salut:é", headers: { "x-a": "b:c" } });
  const message = await echo;
  assert.deepEqual([message.body, message.headers["x-a"]], ["salut:é", "b:c"]);
  const acked = next("/topic/acked");
  const queued = next("/queue/jobs", { ack: "client-individual" });
  client.publish({ destination: "/queue/jobs", body: "1" });
  (await queued).ack();
  assert.equal((await acked).body, "1");
  await client.deactivate();
  await assert.rejects(open({ connectHeaders: { login: "guest", passcode: "x" } }), /Bad CONNECT/);
});

test("un upgrade h2c reste une requête HTTP ordinaire", async () => {
  const headers = { connection: "Upgrade, HTTP2-Settings", upgrade: "h2c", "http2-settings": "" };
  const req = http.get(`${ctx.url}/sse?count=1`, { headers });
  const [res] = await once(req, "response");
  assert.equal(res.statusCode, 200);
  res.resume();
});
