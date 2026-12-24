// Point d'entrée : `npm start`. La première ligne de stdout contient l'URL
// (lue par la fixture `uf-testkit`, avec PORT=0 pour un port libre).
import { createTestServer } from "./server.js";
import { configFromEnv } from "./state.js";

const port = Number(process.env.PORT ?? 4010);
const host = process.env.HOST ?? "127.0.0.1";

let config;
try {
  config = configFromEnv(process.env);
} catch (err) {
  console.error(`configuration invalide : ${err.message}`);
  process.exit(2);
}

const server = createTestServer({ config });
const url = await server.listen(port, host);
console.log(`u-fetch test server : ${url}`);
if (process.env.HTTPS_PORT !== undefined) {
  const secureUrl = await server.listenTls(Number(process.env.HTTPS_PORT), host);
  console.log(`u-fetch test server (https) : ${secureUrl}`);
}
for (const [name, method] of [
  ["MTLS_PORT", "listenMtls"],
  ["EXPIRED_PORT", "listenExpired"],
  ["SELFSIGNED_PORT", "listenSelfSigned"],
  ["GRPC_PORT", "listenGrpc"],
  ["GRPCS_PORT", "listenGrpcs"],
  ["MQTT_PORT", "listenMqtt"],
  ["MQTTS_PORT", "listenMqtts"],
  ["MQTTWS_PORT", "listenMqttws"],
]) {
  if (process.env[name] !== undefined) {
    const url = await server[method](Number(process.env[name]), host);
    console.log(`u-fetch test server (${method.slice(6).toLowerCase()}) : ${url}`);
  }
}
if (process.env.PROXY_PORT !== undefined) {
  const url = await server.listenProxy(Number(process.env.PROXY_PORT), host);
  console.log(`u-fetch test server (proxy) : ${url}`);
}

for (const signal of ["SIGINT", "SIGTERM"]) {
  process.on(signal, () => server.close().then(() => process.exit(0)));
}
