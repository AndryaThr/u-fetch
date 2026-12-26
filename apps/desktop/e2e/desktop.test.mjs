// Parcours de la vraie application de bureau (plan 65), sur des données neuves.
// Binaire : U_FETCH, sinon target/release/uf-desktop.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { once } from "node:events";
import { createServer } from "node:http";
import { tmpdir, userInfo } from "node:os";
import { join, resolve } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createTestServer } from "../../../tests/server/src/server.js";
import { gitServer } from "../../web/e2e/servers.mjs";
import { freePort, launch, until } from "./driver.mjs";

const root = resolve(fileURLToPath(import.meta.url), "../../../..");
const name = process.platform === "win32" ? "uf-desktop.exe" : "uf-desktop";
const built = process.env.U_FETCH ?? join(root, "target/release", name);
const certificate = (file) => join(root, "tests/server/certs", file);

const dir = mkdtempSync(join(tmpdir(), "u-fetch-desktop-"));
const work = join(dir, "work");
// Ni la configuration git, ni les données, ni la langue de la personne.
const env = {
  ...process.env,
  HOME: dir,
  GIT_CONFIG_GLOBAL: join(dir, "gitconfig"),
  GIT_SSL_CAINFO: certificate("ca.crt"),
  GIT_TERMINAL_PROMPT: "0",
  GIT_SSH_COMMAND: `ssh -F ${join(dir, "ssh/config")}`,
};
const git = (cwd, ...args) => {
  const { status, stdout, stderr } = spawnSync("git", args, { cwd, env, encoding: "utf8" });
  assert.equal(status, 0, `git ${args.join(" ")} : ${stderr}`);
  return stdout.trim();
};

let app;
let server;
let url;
let remote;
let sshd;
/** Serveur de feedback : ce qu'il a reçu, sans jamais répondre un numéro. */
const feedback = { server: undefined, calls: [] };

before(async () => {
  mkdirSync(join(dir, "app/data"), { recursive: true });
  mkdirSync(work);
  copyFileSync(built, join(dir, "app", name));
  writeFileSync(join(dir, "app/portable"), "");
  // JSON se lit comme du YAML, chemins de Windows compris.
  const general = { language: "en", collections: { defaultFolder: work } };
  writeFileSync(join(dir, "app/data/settings.yaml"), JSON.stringify({ general }));
  // `openssl` : le magasin de Windows ne connaît pas l'autorité de test.
  const http = process.platform === "win32" ? "[http]\n\tsslBackend = openssl\n" : "";
  writeFileSync(env.GIT_CONFIG_GLOBAL, `[user]\n\tname = Ada\n\temail = ada@example.test\n${http}`);
  server = createTestServer();
  url = await server.listen(0, "127.0.0.1");
  feedback.server = createServer((request, response) => {
    feedback.calls.push(`${request.method} ${request.url}`);
    response.writeHead(503).end();
  });
  feedback.server.listen(0, "127.0.0.1");
  await once(feedback.server, "listening");
  env.UF_FEEDBACK = `http://127.0.0.1:${feedback.server.address().port}`;
  app = await launch(join(dir, "app", name), dir, env);
});

after(async () => {
  await app?.close();
  await remote?.close();
  sshd?.kill();
  await server?.close();
  feedback.server?.close();
  rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
});

/** Étape du parcours ; en cas d'échec, garde l'écran et saute les suivantes. */
let broken = false;
const step = (title, run) =>
  test(title, async (t) => {
    if (broken) return t.skip("une étape précédente a échoué");
    try {
      await run();
    } catch (error) {
      broken = true;
      const image = join(tmpdir(), "u-fetch-desktop-echec.png");
      writeFileSync(image, await app.screenshot().catch(() => ""));
      console.error(`écran : ${image}`);
      throw error;
    }
  });

step("l'application s'ouvre et crée une collection", async () => {
  await app.click("button", "New collection");
  await app.fill("Name", "Shop");
  await app.fill("Parent folder", work);
  await app.click("button", "Create");
  await until("collection sur le disque", () => readdirSync(work).includes("shop"));
});

step("une requête se crée, part et s'enregistre", async () => {
  await app.click("button", "New request");
  await app.click("menuitem", "New request");
  // Le nom se modifie sur place, déjà sélectionné.
  await until("nom à saisir", () =>
    app.evaluate(() => !!document.activeElement.closest("[role=tree]")),
  );
  await app.press("Control", "a");
  await app.type("Orders");
  await app.press("Enter");
  await app.click("treeitem", "Orders", { exact: false });
  await app.fill("URL", `${url}/anything/orders`);
  await app.click("button", "Send");
  await app.see("200 OK");
  await app.see('"/anything/orders"');
  await app.press("Control", "s");
  const file = join(work, "shop/collection/orders.req.yaml");
  await until("requête enregistrée", () => readFileSync(file, "utf8").includes("/anything/orders"));
});

/** Lance une action de la palette. */
async function palette(action) {
  await until("dialogue fermé", () => app.evaluate(() => !document.querySelector("[role=dialog]")));
  await app.press("Control", "k");
  await until("palette", () => app.evaluate(() => document.activeElement.role === "combobox"));
  await app.type(action);
  await app.press("Enter");
}

step("une commande cURL s'importe", async () => {
  await palette("New tab");
  await app.click("button", "Import");
  await app.fill(
    "Paste a cURL command, JSON, YAML or a GraphQL schema",
    `curl -X POST ${url}/anything/import -d a=1`,
  );
  await app.click("button", "Preview");
  await app.click("button", "Import");
  const file = join(work, "import/collection/import.req.yaml");
  await until("requête importée", () => readFileSync(file, "utf8").includes("/anything/import"));
  await app.click("treeitem", "import", { exact: false });
  await app.click("button", "Send");
  await app.see('"/anything/import"');
});

/** Valide tout ce qui a changé dans le dépôt `folder`, depuis l'écran Git. */
async function commit(folder, message) {
  await palette("Git");
  await app.click("button", "Stage all");
  await app.fill("Commit message", message);
  await app.click("button", "Commit");
  await until("commit", () => git(folder, "log", "-1", "--format=%s") === message);
  assert.equal(git(folder, "status", "--porcelain"), "");
}

step("un commit se fait depuis l'écran", async () => {
  await app.click("tab", "Orders", { exact: false });
  await commit(join(work, "shop"), "feat: orders");
  await app.press("Escape");
});

/** Dépôt nu `<dossier>/remote/<name>.git`, avec une collection d'une requête. */
function repository(name) {
  const source = join(dir, "sources", name);
  mkdirSync(join(source, "collection"), { recursive: true });
  writeFileSync(join(source, "ufetch.yaml"), `format: 1\nid: C-${name}\nname: ${name}\n`);
  writeFileSync(join(source, ".gitignore"), ".ufetch/\n");
  writeFileSync(
    join(source, "collection/ping.req.yaml"),
    `format: 1\nid: R-${name}\nname: Ping ${name}\nmethod: GET\nurl: "${url}/anything/ping"\n`,
  );
  git(source, "init", "-q");
  git(source, "add", ".");
  git(source, "commit", "-qm", "init");
  const bare = join(dir, "remote", `${name}.git`);
  git(dir, "clone", "-q", "--bare", source, bare);
  git(bare, "config", "http.receivepack", "true");
  return bare;
}

/** Clone, modification, commit puis push, tout depuis l'écran. */
async function cloneAndPush(name, address) {
  const bare = join(dir, "remote", `${name}.git`);
  await palette("New tab");
  await app.click("button", "Clone");
  await app.fill("Repository URL (HTTPS or SSH)", address);
  await app.fill("Parent folder", work);
  await app.click("button", "Clone");
  await app.click("treeitem", `Ping ${name}`, { exact: false });
  await app.fill("URL", `${url}/anything/${name}`);
  await app.press("Control", "s");
  const file = join(work, name, "collection/ping.req.yaml");
  await until("requête enregistrée", () =>
    readFileSync(file, "utf8").includes(`/anything/${name}`),
  );
  await commit(join(work, name), `feat: ${name}`);
  await app.click("button", "Push");
  await until("push", () => git(bare, "log", "-1", "--format=%s") === `feat: ${name}`);
  await app.press("Escape");
}

step("un dépôt HTTPS se clone, se modifie et se pousse", async () => {
  repository("par-https");
  remote = await gitServer(join(dir, "remote"), "ada", "jeton", {
    cert: readFileSync(certificate("server.crt")),
    key: readFileSync(certificate("server.key")),
  });
  await cloneAndPush("par-https", `https://ada:jeton@localhost:${remote.port}/par-https.git`);
});

/** `sshd` sur 127.0.0.1, pour une clé neuve ; rend l'adresse d'un dépôt. */
async function sshServer() {
  const keys = join(dir, "ssh");
  mkdirSync(keys, { mode: 0o700 });
  for (const key of ["host", "id"])
    spawnSync("ssh-keygen", ["-q", "-t", "ed25519", "-N", "", "-f", join(keys, key)]);
  copyFileSync(join(keys, "id.pub"), join(keys, "authorized_keys"));
  const port = await freePort();
  writeFileSync(
    join(keys, "sshd_config"),
    [
      `Port ${port}`,
      "ListenAddress 127.0.0.1",
      `HostKey ${join(keys, "host")}`,
      `AuthorizedKeysFile ${join(keys, "authorized_keys")}`,
      "PasswordAuthentication no",
      "StrictModes no",
      "UsePAM no",
      "PidFile none",
    ].join("\n"),
  );
  // `sshd` se relance lui-même : il exige son chemin entier.
  sshd = spawn("/usr/sbin/sshd", ["-D", "-f", join(keys, "sshd_config")], { stdio: "inherit" });
  writeFileSync(
    join(keys, "config"),
    [
      "Host depot",
      "  HostName 127.0.0.1",
      `  Port ${port}`,
      `  IdentityFile ${join(keys, "id")}`,
      `  UserKnownHostsFile ${join(keys, "known_hosts")}`,
      "  StrictHostKeyChecking accept-new",
    ].join("\n"),
  );
  return (name) => `${userInfo().username}@depot:${join(dir, "remote", `${name}.git`)}`;
}

// Le serveur OpenSSH est une option de Windows, absente par défaut ; sous Linux, il
// change d'utilisateur, ce qu'interdit l'espace d'`offline.sh` à qui n'est pas root.
const users = process.platform === "linux" && readFileSync("/proc/self/uid_map", "utf8");
if (users && users.trim().split(/\s+/)[2] !== "1")
  step("un dépôt SSH se clone, se modifie et se pousse", async () => {
    repository("par-ssh");
    const address = await sshServer();
    await cloneAndPush("par-ssh", address("par-ssh"));
  });

step("une collection se retire, ses fichiers restent", async () => {
  await app.click("tab", "par-https", { exact: false });
  await app.click("button", "Remove");
  // Avant que le dialogue soit là, « Remove » est encore le bouton de la page.
  await app.see("Also delete the folder from disk");
  await app.click("button", "Remove");
  // Avec les onglets de ses requêtes.
  await until("onglets fermés", () =>
    app.evaluate(
      () =>
        ![...document.querySelectorAll("[role=tab]")].some((tab) =>
          /par-https/.test(tab.textContent),
        ),
    ),
  );
  await palette("New tab");
  await app.see("Shop");
  await until("liste à jour", () =>
    app.evaluate(() => !document.body.innerText.includes("par-https")),
  );
  assert.ok(readdirSync(work).includes("par-https"));
});

step("un feedback ne part qu'au clic sur « Envoyer »", async () => {
  await palette("Send feedback");
  await app.fill("Title", "From the desktop");
  await app.fill("Message", "A message written in the application.");
  // Rien n'est joint sans l'avoir coché.
  assert.equal(
    await app.evaluate(() => document.querySelector("[role=dialog] [type=checkbox]").checked),
    false,
  );
  assert.deepEqual(feedback.calls, []);
  await app.click("button", "Send");
  await app.see("The feedback server cannot be reached");
  assert.ok(feedback.calls.every((call) => call.includes(" /api/feedback")));
  assert.notEqual(feedback.calls.length, 0);
  // L'échec garde le texte, et rien ne repart tout seul.
  const count = feedback.calls.length;
  await app.click("button", "Cancel");
  await palette("Send feedback");
  await until("brouillon gardé", () =>
    app.evaluate(() =>
      [...document.querySelectorAll("[role=dialog] input")].some(
        ({ value }) => value === "From the desktop",
      ),
    ),
  );
  assert.equal(feedback.calls.length, count);
  await app.click("button", "Cancel");
});

step("aucun hôte étranger, aucune erreur", async () => {
  const hosts = await app.evaluate(() => [
    ...new Set(performance.getEntriesByType("resource").map(({ name }) => new URL(name).hostname)),
  ]);
  const own = new Set(["localhost", "tauri.localhost", "ipc.localhost", "uf.localhost", ""]);
  assert.deepEqual(
    hosts.filter((host) => !own.has(host)),
    [],
  );
  assert.deepEqual(app.problems, []);
});
