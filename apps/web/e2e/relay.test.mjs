// Critères des plans 67 et 68 : par un relais d'équipe, la page joint les API qui
// n'autorisent pas les navigateurs.
import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { enter, erase, serve, stop, temporary, visit } from "./harness.mjs";
import { api } from "./servers.mjs";

const TOKEN = "un-jeton-assez-long-pour-ada";

let dir;
let server;
let relay;
let w;

// Avec un point final, `localhost` n'est plus reconnu comme cet ordinateur par la
// page : elle passe par le relais, comme pour n'importe quel hôte.
const distant = ({ port }) => `localhost.:${port}`;

before(async () => {
  dir = temporary();
  server = await api();
  writeFileSync(join(dir, "team.txt"), `ada ${TOKEN}\n`);
  relay = await serve(dir, [
    "--relay",
    "--host=127.0.0.1",
    "--tokens=team.txt",
    `--allowed-hosts=${distant(server)}`,
  ]);
  w = await visit(dir, "en-US");
});

after(async () => {
  await w?.context.close();
  if (relay) await stop(relay.child);
  await server?.close();
  erase(dir);
});

test("une API sans CORS répond par le relais", async () => {
  const { page } = w;
  await page.goto(`http://127.0.0.1:${relay.shown.port}/#relay=${TOKEN}`);
  await enter(page);
  await page.getByRole("button", { name: "New collection" }).first().click();
  assert.ok(!page.url().includes(TOKEN), page.url());
  const dialog = page.getByRole("dialog");
  await dialog.locator("input").first().fill("Shop");
  await dialog.getByRole("button", { name: "Browse…" }).click();
  await page.getByRole("button", { name: "In the browser" }).click();
  await page.getByLabel("Folder name").fill("work");
  await page.keyboard.press("Enter");
  await dialog.getByRole("button", { name: "Create" }).click();
  await page.getByRole("button", { name: "New request" }).click();
  await page.getByRole("menuitem", { name: "New request" }).click();
  const name = page.getByRole("tree").getByRole("textbox");
  await name.fill("List");
  await name.press("Enter");
  await name.waitFor({ state: "detached" });
  await page.getByRole("treeitem", { name: /List/ }).click();
  await page.getByLabel("URL", { exact: true }).fill(`http://${distant(server)}/closed/list`);
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await page.getByText("/closed/list").last().waitFor();
});

test("le relais ne rend pas les fonctions du bureau", async () => {
  const rail = w.page.getByRole("navigation").first();
  await rail.getByRole("button", { name: "More features in the desktop app" }).waitFor();
  assert.equal(await rail.getByRole("button", { name: "Git" }).count(), 0);
});

test("la page n'a parlé qu'au relais, sans erreur", () => {
  assert.deepEqual([...w.hosts], [`127.0.0.1:${relay.shown.port}`]);
  assert.deepEqual(w.problems, []);
});
