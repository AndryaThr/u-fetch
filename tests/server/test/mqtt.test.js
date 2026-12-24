import assert from "node:assert/strict";
import { once } from "node:events";
import { after, before, test } from "node:test";
import mqtt from "mqtt";
import { createTestServer } from "../src/server.js";

let server;
let url;
let socketUrl;

before(async () => {
  server = createTestServer();
  await server.listen(0);
  url = await server.listenMqtt(0);
  socketUrl = await server.listenMqttws(0);
});
after(() => server.close());

const connect = (address, options) =>
  mqtt.connectAsync(address, { reconnectPeriod: 0, ...options });

for (const protocolVersion of [4, 5]) {
  test(`publication, retain et last will (protocole ${protocolVersion})`, async () => {
    const root = `t${protocolVersion}`;
    const listener = await connect(url, { protocolVersion });
    await listener.subscribeAsync([`${root}/#`], { qos: 2 });
    for (const qos of [0, 1, 2]) {
      const got = once(listener, "message");
      await listener.publishAsync(`${root}/a`, `m${qos}`, { qos });
      const [topic, payload, packet] = await got;
      assert.deepEqual([topic, String(payload), packet.qos], [`${root}/a`, `m${qos}`, qos]);
    }
    const doomed = await connect(socketUrl, {
      protocolVersion,
      will: { topic: `${root}/will`, payload: Buffer.from("offline"), qos: 1, retain: true },
    });
    const will = once(listener, "message");
    doomed.stream.destroy();
    assert.equal(String((await will)[1]), "offline");
    const late = await connect(url, { protocolVersion });
    const kept = once(late, "message");
    await late.subscribeAsync(`${root}/will`);
    assert.equal((await kept)[2].retain, true);
    await Promise.all([listener.endAsync(), late.endAsync()]);
  });
}

test("mauvais mot de passe refusé", async () => {
  await assert.rejects(connect(url, { username: "mqtt", password: "faux" }));
  await (await connect(url, { username: "mqtt", password: "mqtt" })).endAsync();
});
