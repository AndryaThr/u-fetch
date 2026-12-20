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

for (const signal of ["SIGINT", "SIGTERM"]) {
  process.on(signal, () => server.close().then(() => process.exit(0)));
}
