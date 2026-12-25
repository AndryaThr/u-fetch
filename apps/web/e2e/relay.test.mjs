// Critères des plans 67 et 68 : par un relais d'équipe, la page joint les API qui
// n'autorisent pas les navigateurs, et travaille avec un dépôt git distant.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { enter, erase, serve, stop, temporary, visit } from "./harness.mjs";
import { api, gitServer } from "./servers.mjs";

const TOKEN = "un-jeton-assez-long-pour-ada";
const SECRET = "jeton-de-la-forge";

let dir;
let server;
let forge;
let relay;
let w;

function git(cwd, ...args) {
  const done = spawnSync("git", args, { cwd, encoding: "utf8" });
  assert.equal(done.status, 0, done.stderr);
  return done.stdout.trim();
}

// Avec un point final, `localhost` n'est plus reconnu comme cet ordinateur par la
// page : elle passe par le relais, comme pour n'importe quel hôte.
const distant = ({ port }) => `localhost.:${port}`;

before(async () => {
  dir = temporary();
  const seed = join(dir, "seed");
  mkdirSync(join(seed, "collection"), { recursive: true });
  server = await api();
  writeFileSync(join(seed, "ufetch.yaml"), "format: 1\nid: C1\nname: Shop\n");
  writeFileSync(join(seed, ".gitignore"), ".ufetch/\n");
  writeFileSync(
    join(seed, "collection/list.req.yaml"),
    `format: 1\nid: R1\nname: List\nmethod: GET\nurl: "http://${distant(server)}/closed/list"\n`,
  );
  git(seed, "init", "--quiet", "--initial-branch=main");
  git(seed, "add", "--all");
  git(seed, "-c", "user.name=Ada", "-c", "user.email=ada@example.com", "commit", "-qm", "init");
  git(dir, "clone", "--quiet", "--bare", "seed", "shop.git");
  git(join(dir, "shop.git"), "config", "http.receivepack", "true");
  forge = await gitServer(dir, "ada", SECRET);
  writeFileSync(join(dir, "team.txt"), `ada ${TOKEN}\n`);
  relay = await serve(dir, [
    "--relay",
    "--host=127.0.0.1",
    "--tokens=team.txt",
    `--allowed-hosts=${distant(server)},${distant(forge)}`,
  ]);
  w = await visit(dir, "en-US");
});

after(async () => {
  await w?.context.close();
  if (relay) await stop(relay.child);
  await server?.close();
  await forge?.close();
  erase(dir);
});

test("un dépôt distant se clone avec un compte, gardé dans le coffre", async () => {
  const { page } = w;
  await page.goto(`http://127.0.0.1:${relay.shown.port}/#relay=${TOKEN}`);
  await enter(page);
  await page.getByRole("button", { name: "Clone" }).click();
  assert.ok(!page.url().includes(TOKEN), page.url());
  const dialog = page.getByRole("dialog");
  await dialog
    .locator("input")
    .first()
    .fill(`http://${distant(forge)}/shop.git`);
  await dialog.getByRole("button", { name: "Browse…" }).click();
  await page.getByRole("button", { name: "In the browser" }).click();
  await page.getByLabel("Folder name").fill("work");
  await page.keyboard.press("Enter");
  await dialog.getByRole("button", { name: "Clone" }).click();
  await page.getByLabel("User name").fill("ada");
  await page.keyboard.press("Enter");
  await page.getByLabel("Access token").fill(SECRET);
  await page.keyboard.press("Enter");
  // Un coffre neuf demande sa phrase de passe deux fois.
  for (const label of ["Passphrase", "Passphrase again"]) {
    await page.getByLabel(label, { exact: true }).fill("une phrase de passe");
    await page.keyboard.press("Enter");
  }
  await page.getByText("Shop", { exact: true }).first().dblclick();
  await page.getByRole("treeitem", { name: /List/ }).waitFor();
});

test("une API sans CORS répond par le relais", async () => {
  const { page } = w;
  await page.getByRole("treeitem", { name: /List/ }).click();
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await page.getByText("/closed/list").last().waitFor();
});

test("une modification est commitée, poussée, et identique dans un autre clone", async () => {
  const { page } = w;
  const url = `http://${distant(server)}/closed/changed`;
  await page.getByLabel("URL", { exact: true }).fill(url);
  await page.keyboard.press("Control+s");
  await page.getByRole("button", { name: "Git", exact: true }).click();
  await page.getByRole("button", { name: "Stage all", exact: true }).click();
  await page.getByLabel("Commit message").fill("feat: change the list");
  await page.getByRole("button", { name: "Commit", exact: true }).click();
  await page.getByRole("button", { name: /^Push/ }).click();
  const bare = join(dir, "shop.git");
  for (let tries = 0; git(bare, "rev-list", "--count", "main") === "1"; tries++) {
    assert.ok(tries < 50, "le push n'est pas arrivé");
    await page.waitForTimeout(200);
  }
  assert.equal(git(bare, "log", "-1", "--format=%s", "main"), "feat: change the list");
  git(dir, "clone", "--quiet", "shop.git", "again");
  const file = readFileSync(join(dir, "again/collection/list.req.yaml"), "utf8");
  assert.ok(file.includes(url), file);
  assert.equal(git(bare, "show", "--stat", "--format=", "main").split("\n").length, 2);
});

test("la page n'a parlé qu'au relais, sans erreur", () => {
  assert.deepEqual([...w.hosts], [`127.0.0.1:${relay.shown.port}`]);
  assert.deepEqual(w.problems, []);
});
