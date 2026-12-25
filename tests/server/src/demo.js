// `yarn demo` : le serveur de test sur les ports qu'attendent les collections
// d'`examples/demo`, ouvert aux pages web de cette machine.
const PORTS = [
  "PORT",
  "HTTPS_PORT",
  "MTLS_PORT",
  "EXPIRED_PORT",
  "SELFSIGNED_PORT",
  "GRPC_PORT",
  "GRPCS_PORT",
  "MQTT_PORT",
  "MQTTS_PORT",
  "MQTTWS_PORT",
  "PROXY_PORT",
];
for (const [index, name] of PORTS.entries()) process.env[name] ??= String(4010 + index);
process.env.CORS ??= "1";
await import("./index.js");
