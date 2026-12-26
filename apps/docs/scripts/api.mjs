// Site, application, administration et serveur ensemble, sur cet ordinateur : `yarn site:dev`.
// La base est remplie d'exemples et le compte est local ; rien de cela n'existe dans une
// construction publiée du serveur.
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { createInterface } from "node:readline";
import { DIST, ROOT } from "./build.mjs";
import { serve } from "./serve.mjs";

/** Compte créé par `u-fetch-api dev`. */
export const ACCOUNT = { email: "dev@localhost", password: "mot-de-passe-local" };

/** Démarre tout ; `close` arrête et efface la base. */
export async function start({ port = 0, dist = DIST } = {}) {
  execFileSync("cargo", ["build", "-q", "-p", "u-fetch-api"], { cwd: ROOT, stdio: "inherit" });
  let address;
  const site = await serve(port, dist, () => address);
  const base = `http://localhost:${site.address().port}`;
  const data = mkdtempSync(join(tmpdir(), "uf-api-"));
  const exe = process.platform === "win32" ? "u-fetch-api.exe" : "u-fetch-api";
  const api = spawn(join(ROOT, "target", "debug", exe), ["dev"], {
    windowsHide: true,
    stdio: ["ignore", "pipe", "inherit"],
    env: {
      ...process.env,
      UF_API_ORIGIN: base,
      UF_API_ADDR: "127.0.0.1:0",
      UF_API_DATA: data,
      UF_API_SECRET: "secret-du-developpement-0123456789",
      UF_API_VERSIONS: join(dist, "downloads", "versions.json"),
    },
  });
  const lines = createInterface({ input: api.stdout });
  address = await new Promise((resolve, reject) => {
    lines.on("line", (line) => {
      const found = /écoute sur (http:\S+)/.exec(line);
      if (found) resolve(found[1]);
    });
    api.on("exit", (code) => reject(new Error(`u-fetch-api s'est arrêté (${code})`)));
  });
  return {
    base,
    close: async () => {
      site.close();
      api.removeAllListeners("exit");
      const ended = new Promise((resolve) => api.on("exit", resolve));
      api.kill();
      await ended;
      rmSync(data, { recursive: true, force: true });
    },
  };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { base, close } = await start({ port: Number(process.env.PORT ?? 4174) });
  console.log(`site : ${base}/`);
  console.log(`administration : ${base}/admin/ (${ACCOUNT.email}, ${ACCOUNT.password})`);
  process.on("SIGINT", () => void close().then(() => process.exit()));
}
